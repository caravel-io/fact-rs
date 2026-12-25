//! Small helpers shared by the sections.

/// One spelling per architecture on every platform.
pub fn arch(machine: &str) -> String {
    match machine.to_ascii_lowercase().as_str() {
        "amd64" | "x86_64" => "x86_64".into(),
        "arm64" | "aarch64" => "aarch64".into(),
        "x86" | "i386" | "i486" | "i586" | "i686" => "x86".into(),
        m if m.starts_with("armv") => "arm".into(),
        m => m.into(),
    }
}

/// Trim a firmware string, dropping the filler vendors leave in unset fields.
pub fn firmware_string(s: &str) -> Option<String> {
    let s = s.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    let filler = [
        "",
        "none",
        "default string",
        "not specified",
        "not available",
        "not applicable",
        "n/a",
        "to be filled by o.e.m.",
        "system manufacturer",
        "system product name",
        "system serial number",
        "o.e.m.",
        "0",
        "00000000-0000-0000-0000-000000000000",
        "ffffffff-ffff-ffff-ffff-ffffffffffff",
    ];
    (!filler.contains(&s.to_ascii_lowercase().as_str())).then(|| s.to_string())
}

/// Read a file as trimmed text. Bytes that are not UTF-8 are replaced.
#[cfg(unix)]
pub fn read(path: impl AsRef<std::path::Path>) -> crate::Result<String> {
    let path = path.as_ref();
    match std::fs::read(path) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).trim().to_string()),
        Err(e) => Err(format!("reading {}: {e}", path.display())),
    }
}

/// A string from `HKEY_LOCAL_MACHINE`, if set.
#[cfg(windows)]
pub fn registry(key: &str, value: &str) -> Option<String> {
    let key = windows_registry::LOCAL_MACHINE.open(key).ok()?;
    let s = key.get_string(value).ok()?.trim().to_string();
    (!s.is_empty()).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arch_has_one_spelling() {
        for (machine, expected) in [
            ("AMD64", "x86_64"),
            ("ARM64", "aarch64"),
            ("arm64", "aarch64"),
            ("i686", "x86"),
            ("armv7l", "arm"),
            ("riscv64", "riscv64"),
        ] {
            assert_eq!(arch(machine), expected);
        }
    }

    #[test]
    fn firmware_filler_is_dropped() {
        assert_eq!(firmware_string("Dell Inc.\n").as_deref(), Some("Dell Inc."));
        assert_eq!(firmware_string("board\0").as_deref(), Some("board"));
        assert_eq!(firmware_string("To Be Filled By O.E.M."), None);
        assert_eq!(firmware_string(" "), None);
    }
}
