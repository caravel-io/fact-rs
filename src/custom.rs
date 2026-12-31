//! Facts supplied by the administrator as files and programs in directories.

use crate::Warnings;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_OUTPUT: u64 = 1024 * 1024;

/// The built-in sections, which custom facts cannot replace.
const RESERVED: [&str; 9] = [
    "os", "kernel", "cpu", "memory", "network", "mounts", "disks", "hardware", "system",
];

type Facts = Map<String, Value>;

pub fn collect(dirs: &[&Path]) -> (Facts, Warnings) {
    collect_within(dirs, TIMEOUT)
}

fn collect_within(dirs: &[&Path], timeout: Duration) -> (Facts, Warnings) {
    let mut facts = Facts::new();
    let mut warnings = Warnings::default();
    let mut all = vec![];
    for dir in dirs {
        match files(dir) {
            Ok(files) => all.extend(files),
            Err(e) => warnings.add(&dir.to_string_lossy(), e),
        }
    }
    // A thread each: they mostly wait for programs, so the CPU count is no limit.
    let results: Vec<_> = thread::scope(|s| {
        let running: Vec<_> = all
            .iter()
            .map(|file| s.spawn(move || load(file, timeout)))
            .collect();
        running
            .into_iter()
            .map(|t| {
                t.join()
                    .unwrap_or_else(|_| Err("could not be read: internal error".into()))
            })
            .collect()
    });
    let mut origins = HashMap::new();
    for (file, result) in all.iter().zip(results) {
        let path = file.to_string_lossy();
        match result {
            Ok(loaded) => {
                for (key, value) in loaded {
                    // Overriding an earlier directory is what several are for.
                    if let Some(earlier) = origins.insert(key.clone(), file)
                        && earlier.parent() == file.parent()
                    {
                        let earlier = earlier.display();
                        warnings.add(&path, format!("replaces '{key}' from {earlier}"));
                    }
                    facts.insert(key, value);
                }
            }
            Err(e) => warnings.add(&path, e),
        }
    }
    (facts, warnings)
}

/// The files to consider, by name. Hidden files and what editors and package managers
/// leave behind are not among them.
fn files(dir: &Path) -> crate::Result<Vec<PathBuf>> {
    if !dir.exists() {
        return Ok(vec![]);
    }
    check_trusted(dir)?;
    let entries = std::fs::read_dir(dir).map_err(|e| format!("reading {}: {e}", dir.display()))?;
    let leftovers = [
        "~",
        ".bak",
        ".orig",
        ".swp",
        ".rpmsave",
        ".rpmnew",
        ".rpmorig",
        ".dpkg-old",
        ".dpkg-dist",
        ".dpkg-new",
        ".dpkg-tmp",
    ];
    let mut files: Vec<_> = entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            !name.starts_with('.') && !leftovers.iter().any(|l| name.ends_with(l))
        })
        .map(|e| e.path())
        .filter(|p| !p.is_dir())
        .collect();
    files.sort();
    Ok(files)
}

fn load(file: &Path, timeout: Duration) -> crate::Result<Facts> {
    let real = check_trusted(file)?;
    let extension = file
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let read = || std::fs::read_to_string(&real).map_err(|e| e.to_string());
    match extension.as_str() {
        "yaml" | "yml" => parse_yaml(&read()?),
        "json" | "jsonc" => parse_json(&read()?),
        _ => {
            let command = command(&real, &extension)
                .ok_or("is neither a .yaml, .yml, .json or .jsonc file nor executable")?;
            let output = run(command, timeout)?;
            if output.trim_start().starts_with(['{', '/']) {
                parse_json(&output)
            } else {
                parse_yaml(&output)
            }
        }
    }
}

fn parse_yaml(text: &str) -> crate::Result<Facts> {
    // An empty or fully commented-out file is no facts, not a mistake.
    if text.lines().all(|l| {
        let l = l.trim();
        l.is_empty() || l.starts_with('#') || l == "---"
    }) {
        return Ok(Facts::new());
    }
    as_facts(serde_saphyr::from_str(text).map_err(|e| format!("not valid YAML: {e}"))?)
}

fn parse_json(text: &str) -> crate::Result<Facts> {
    let json = without_comments(text);
    if json.trim().is_empty() {
        return Ok(Facts::new());
    }
    as_facts(serde_json::from_str(&json).map_err(|e| format!("not valid JSON: {e}"))?)
}

fn as_facts(value: Value) -> crate::Result<Facts> {
    let Value::Object(facts) = value else {
        return Err("must be a mapping of fact names to values".into());
    };
    match RESERVED.iter().find(|name| facts.contains_key(**name)) {
        Some(name) => Err(format!("ignored, it sets the built-in fact '{name}'")),
        None => Ok(facts),
    }
}

/// Turn JSONC into JSON: blank out comments and trailing commas, keeping positions so
/// errors point at the right line and column.
fn without_comments(text: &str) -> String {
    let mut out: Vec<char> = Vec::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    // Where the last comma is, while only blanks have followed it.
    let mut comma = None;
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                comma = None;
                out.push(c);
                while let Some(c) = chars.next() {
                    out.push(c);
                    match c {
                        '\\' => out.extend(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '/' if chars.peek() == Some(&'/') => {
                out.push(' ');
                while let Some(c) = chars.next_if(|c| *c != '\n') {
                    out.push(blank(c));
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                out.extend([' ', ' ']);
                chars.next();
                let mut previous = ' ';
                for c in chars.by_ref() {
                    out.push(blank(c));
                    if previous == '*' && c == '/' {
                        break;
                    }
                    previous = c;
                }
            }
            ',' => {
                comma = Some(out.len());
                out.push(c);
            }
            '}' | ']' => {
                if let Some(at) = comma.take() {
                    out[at] = ' ';
                }
                out.push(c);
            }
            c => {
                if !c.is_whitespace() {
                    comma = None;
                }
                out.push(c);
            }
        }
    }
    out.into_iter().collect()
}

/// These run as root, so nobody else may be able to change the file, or swap it by
/// changing a directory above it. Links are followed first, and the path without links is returned: only
/// that one was checked, as somebody else may be able to change a link.
#[cfg(unix)]
fn check_trusted(path: &Path) -> crate::Result<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let real = path.canonicalize().map_err(|e| e.to_string())?;
    let me = rustix::process::geteuid().as_raw();
    for part in real.ancestors() {
        let meta = part.metadata().map_err(|e| e.to_string())?;
        // In a sticky directory such as /tmp others cannot replace our files.
        let sticky = meta.is_dir() && part != real && meta.mode() & 0o1000 != 0;
        if meta.uid() != 0 && meta.uid() != me {
            return Err(format!(
                "skipped, {} belongs to another user",
                part.display()
            ));
        }
        if meta.mode() & 0o022 != 0 && !sticky {
            return Err(format!(
                "skipped, {} is writable by other users",
                part.display()
            ));
        }
    }
    Ok(real)
}

#[cfg(not(unix))]
fn check_trusted(path: &Path) -> crate::Result<PathBuf> {
    Ok(path.to_path_buf())
}

/// How to run `file`, if it can be run.
#[cfg(unix)]
fn command(file: &Path, _: &str) -> Option<Command> {
    use std::os::unix::{fs::PermissionsExt, process::CommandExt};
    let mode = file.metadata().ok()?.permissions().mode();
    (mode & 0o111 != 0).then(|| {
        let mut command = Command::new(file);
        // Its own group, so a timeout also ends whatever it started.
        command.process_group(0);
        command
    })
}

#[cfg(not(unix))]
fn command(file: &Path, extension: &str) -> Option<Command> {
    match extension {
        "exe" | "com" | "bat" | "cmd" => Some(Command::new(file)),
        "ps1" => {
            let mut command = Command::new("powershell");
            command
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(file);
            Some(command)
        }
        _ => None,
    }
}

fn kill(child: &mut Child) {
    #[cfg(unix)]
    {
        use rustix::process::{Pid, Signal, kill_process_group};
        let _ = kill_process_group(Pid::from_child(child), Signal::KILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn run(mut command: Command, timeout: Duration) -> crate::Result<String> {
    let deadline = Instant::now() + timeout;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not be run: {e}"))?;
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        kill(&mut child);
        return Err("its output could not be read".into());
    };
    let stdout = read_in_background(stdout);
    let stderr = read_in_background(stderr);

    let timed_out = || format!("did not finish within {} seconds", timeout.as_secs_f32());
    let left = || deadline.saturating_duration_since(Instant::now());
    // Both pipes close when the program and everything it started are done with them.
    let output = stdout.recv_timeout(left());
    let errors = stderr.recv_timeout(left());
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if !left().is_zero() => thread::sleep(Duration::from_millis(5)),
            _ => break None,
        }
    };
    let (Some(status), Ok(output), Ok(errors)) = (status, output, errors) else {
        kill(&mut child);
        return Err(timed_out());
    };
    if !status.success() {
        let errors = String::from_utf8_lossy(&errors);
        let detail: String = errors.trim().chars().take(500).collect();
        let colon = if detail.is_empty() { "" } else { ": " };
        return Err(format!("failed with {status}{colon}{detail}"));
    }
    if output.len() as u64 > MAX_OUTPUT {
        return Err("printed more than 1 MiB".into());
    }
    String::from_utf8(output).map_err(|_| "printed text that is not UTF-8".into())
}

/// Read a pipe to its end without blocking the caller. Output past the limit is read
/// and dropped, so the program is not left waiting.
fn read_in_background(mut pipe: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = vec![];
        let _ = pipe.by_ref().take(MAX_OUTPUT + 1).read_to_end(&mut bytes);
        let _ = std::io::copy(&mut pipe, &mut std::io::sink());
        let _ = send.send(bytes);
    });
    receive
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    #[test]
    fn jsonc() {
        let facts = parse_json(
            "// leading\n{\n  \"url\": \"http://x//y\", /* a, b */\n  \"quote\": \"\\\"//\",\n  \
             \"list\": [1, 2, /* last */ ], // end\n}\n",
        )
        .unwrap();
        assert_eq!(
            Value::Object(facts),
            json!({"url": "http://x//y", "quote": "\"//", "list": [1, 2]})
        );
        assert!(parse_json("{\"a\": 1,, }").is_err());
        assert!(parse_json("{\"a\": 1").unwrap_err().contains("line 1"));
        assert!(parse_json("[1]").is_err());
        assert_eq!(parse_json("// nothing\n").unwrap(), Facts::new());
    }

    /// Unquoted `yes` and `no` are booleans, as in Puppet and Ansible.
    #[test]
    fn yaml() {
        let facts = parse_yaml("---\nrole: web\ntier: 2\nno: no\nnested:\n  - a: 1.5\n").unwrap();
        assert_eq!(
            Value::Object(facts),
            json!({"role": "web", "tier": 2, "no": false, "nested": [{"a": 1.5}]})
        );
        assert!(parse_yaml("just text").is_err());
        assert!(parse_yaml("a: [1").is_err());
        assert_eq!(parse_yaml("# role: web\n").unwrap(), Facts::new());
    }

    #[test]
    fn built_in_names_are_reserved_and_the_rest_serialize_beside_them() {
        let mut facts = crate::Facts {
            os: Some(Default::default()),
            kernel: Some(Default::default()),
            cpu: Some(Default::default()),
            memory: Some(Default::default()),
            network: Some(Default::default()),
            mounts: Some(Default::default()),
            disks: Some(Default::default()),
            hardware: Some(Default::default()),
            system: Some(Default::default()),
            custom: Facts::new(),
        };
        let json = serde_json::to_value(&facts).unwrap();
        let mut names: Vec<_> = json
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut reserved = RESERVED.to_vec();
        names.sort();
        reserved.sort();
        assert_eq!(names, reserved);

        facts.custom.insert("role".into(), json!("web"));
        let json = serde_json::to_value(&facts).unwrap();
        assert_eq!(json["role"], "web");
        assert_eq!(serde_json::from_value::<crate::Facts>(json).unwrap(), facts);
    }

    /// What was checked is what runs, also if somebody changes the link in between.
    #[cfg(unix)]
    #[test]
    fn a_program_is_run_by_its_real_path() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let facts = dir.path().join("facts.d");
        std::fs::create_dir(&facts).unwrap();
        let real = dir.path().canonicalize().unwrap().join("real");
        std::fs::write(&real, "#!/bin/sh\necho \"ran: $0\"\n").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o755)).unwrap();
        symlink(&real, facts.join("link")).unwrap();
        let found = load(&facts.join("link"), Duration::from_secs(10)).unwrap();
        assert_eq!(found["ran"], json!(real.display().to_string()));
    }

    #[test]
    fn files_merge_by_name() {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in [
            ("a.yaml", "role: web\nsite: oslo\n"),
            ("b.json", "{\"role\": \"db\"}"),
            ("c.json", "{oops"),
            ("d.yaml", "os: mine\nother: 1\n"),
            (".hidden.yaml", "hidden: true"),
            ("a.yaml.rpmsave", "old: true"),
        ] {
            fs::write(dir.path().join(name), text).unwrap();
        }
        let (facts, warnings) = collect(&[dir.path()]);
        assert_eq!(Value::Object(facts), json!({"role": "db", "site": "oslo"}));
        let messages: Vec<_> = warnings.0.iter().map(|w| w.message.as_str()).collect();
        let a = dir.path().join("a.yaml");
        assert_eq!(messages[0], format!("replaces 'role' from {}", a.display()));
        assert!(messages[1].starts_with("not valid JSON"));
        assert_eq!(messages[2], "ignored, it sets the built-in fact 'os'");
        assert_eq!(messages.len(), 3);
        assert!(warnings.0[0].fact.ends_with("b.json"));

        let (facts, warnings) = collect(&[&dir.path().join("missing")]);
        assert!(facts.is_empty() && warnings.0.is_empty());
    }

    #[test]
    fn later_directories_win() {
        let root = tempfile::tempdir().unwrap();
        let (one, two) = (root.path().join("one"), root.path().join("two"));
        for (dir, name, text) in [
            (&one, "z.yaml", "role: web\nsite: oslo\n"),
            (&two, "a.yaml", "role: db\n"),
        ] {
            fs::create_dir(dir).unwrap();
            fs::write(dir.join(name), text).unwrap();
        }
        let missing = root.path().join("missing");
        let (facts, warnings) = collect(&[&one, &missing, &two]);
        assert_eq!(Value::Object(facts), json!({"role": "db", "site": "oslo"}));
        assert!(warnings.0.is_empty(), "{:?}", warnings.0);
        let (facts, _) = collect(&[&two, &one]);
        assert_eq!(facts["role"], "web");
    }

    #[cfg(windows)]
    #[test]
    fn windows_programs() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.cmd"), "@echo batch: 1\r\n").unwrap();
        fs::write(
            dir.path().join("b.ps1"),
            "@{shell = 2} | ConvertTo-Json\r\n",
        )
        .unwrap();
        let (facts, warnings) = collect_within(&[dir.path()], Duration::from_secs(60));
        assert_eq!(
            Value::Object(facts),
            json!({"batch": 1, "shell": 2}),
            "{:?}",
            warnings.0
        );
    }

    #[cfg(unix)]
    mod unix {
        use super::*;
        use std::os::unix::fs::PermissionsExt;

        fn write(dir: &Path, name: &str, mode: u32, text: &str) {
            let path = dir.join(name);
            fs::write(&path, text).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        }

        #[test]
        fn programs_run_in_parallel() {
            let dir = tempfile::tempdir().unwrap();
            for n in 0..20 {
                let script = format!("#!/bin/sh\nsleep 0.5\necho 'fact{n}: {n}'\n");
                write(dir.path(), &format!("p{n}"), 0o755, &script);
            }
            write(
                dir.path(),
                "j.sh",
                0o755,
                "#!/bin/sh\necho '{\"json\": true}'\n",
            );
            let started = Instant::now();
            let (facts, warnings) = collect(&[dir.path()]);
            assert!(warnings.0.is_empty(), "{:?}", warnings.0);
            assert_eq!(facts.len(), 21);
            assert_eq!(facts["fact7"], 7);
            assert!(started.elapsed() < Duration::from_secs(5));
        }

        #[test]
        fn bad_programs_are_skipped() {
            let dir = tempfile::tempdir().unwrap();
            write(
                dir.path(),
                "a_fails",
                0o755,
                "#!/bin/sh\necho no >&2; exit 3\n",
            );
            write(
                dir.path(),
                "b_hangs",
                0o755,
                "#!/bin/sh\necho 'a: 1'; sleep 60\n",
            );
            write(
                dir.path(),
                "c_leaves_child",
                0o755,
                "#!/bin/sh\nsleep 60 &\necho 'a: 1'\n",
            );
            write(
                dir.path(),
                "d_floods",
                0o755,
                "#!/bin/sh\nhead -c 3000000 /dev/zero\n",
            );
            write(dir.path(), "e_plain", 0o644, "a: 1\n");
            write(dir.path(), "f_open", 0o777, "#!/bin/sh\necho 'a: 1'\n");
            write(dir.path(), "g_good", 0o755, "#!/bin/sh\necho 'good: 1'\n");
            let started = Instant::now();
            let (facts, warnings) = collect_within(&[dir.path()], Duration::from_secs(1));
            assert!(started.elapsed() < Duration::from_secs(10));
            assert_eq!(Value::Object(facts), json!({"good": 1}));
            let expected = [
                "a_fails: failed with exit status: 3: no",
                "b_hangs: did not finish within 1 seconds",
                "c_leaves_child: did not finish within 1 seconds",
                "d_floods: printed more than 1 MiB",
                "e_plain: is neither",
                "f_open: skipped, ",
            ];
            assert_eq!(warnings.0.len(), expected.len(), "{:?}", warnings.0);
            for (warning, start) in warnings.0.iter().zip(expected) {
                let (name, message) = start.split_once(": ").unwrap();
                assert!(warning.fact.ends_with(name), "{warning}");
                assert!(warning.message.starts_with(message), "{warning}");
            }
        }

        #[test]
        fn a_directory_others_can_change_is_not_used() {
            let dir = tempfile::tempdir().unwrap();
            let facts_d = dir.path().join("facts.d");
            fs::create_dir(&facts_d).unwrap();
            write(&facts_d, "a.yaml", 0o644, "a: 1\n");
            fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o777)).unwrap();
            let (facts, warnings) = collect(&[&facts_d]);
            assert!(facts.is_empty());
            assert!(warnings.0[0].message.contains("writable by other users"));
        }
    }
}
