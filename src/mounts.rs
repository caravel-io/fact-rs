use crate::{Mount, Result, Warnings};
use std::collections::BTreeMap;

#[cfg(target_os = "linux")]
pub fn collect(warnings: &mut Warnings) -> Result<BTreeMap<String, Mount>> {
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    let table = std::fs::read("/proc/self/mounts")
        .map_err(|e| format!("reading /proc/self/mounts: {e}"))?;
    let mut mounts = BTreeMap::new();
    for (path, mut mount) in parse_mounts(&table) {
        let location = String::from_utf8_lossy(&path).into_owned();
        // Asking a network filesystem about itself can hang if its server is gone.
        if !is_network(&mount.filesystem) {
            let path = Path::new(std::ffi::OsStr::from_bytes(&path));
            // Containers mount single files such as /etc/hosts from the host's disk.
            if !path.is_dir() {
                continue;
            }
            match rustix::fs::statvfs(path) {
                Ok(s) => mount.size_bytes = Some(s.f_blocks * s.f_frsize),
                // Only root may look at some, such as those of FUSE.
                Err(rustix::io::Errno::ACCESS | rustix::io::Errno::PERM) => {}
                Err(e) => warnings.add("mounts", format!("size of {location}: {e}")),
            }
        }
        // A later mount hides an earlier one at the same place.
        mounts.insert(location, mount);
    }
    Ok(mounts)
}

#[cfg(target_os = "linux")]
fn is_network(filesystem: &str) -> bool {
    [
        "nfs",
        "nfs4",
        "cifs",
        "smb3",
        "smbfs",
        "ceph",
        "glusterfs",
        "lustre",
        "beegfs",
        "gpfs",
        "afs",
        "9p",
        "virtiofs",
        "fuse.sshfs",
        "fuse.glusterfs",
        "fuse.ceph",
        "fuse.s3fs",
        "fuse.rclone",
    ]
    .contains(&filesystem)
}

/// The real filesystems in a mount table, with the raw bytes of each mount point.
#[cfg(target_os = "linux")]
fn parse_mounts(table: &[u8]) -> Vec<(Vec<u8>, Mount)> {
    // Mounts that come and go with containers.
    let transient = [
        "/run/",
        "/var/lib/docker/",
        "/var/lib/containers/",
        "/var/lib/containerd/",
        "/var/lib/kubelet/",
    ];
    let text = |b: &[u8]| String::from_utf8_lossy(&unescape(b)).into_owned();
    table
        .split(|b| *b == b'\n')
        .filter_map(|line| {
            let mut fields = line.split(|b| *b == b' ');
            let device = text(fields.next()?);
            let path = unescape(fields.next()?);
            let filesystem = text(fields.next()?);
            let options = text(fields.next()?);

            let real = device.starts_with("/dev/") && filesystem != "devtmpfs"
                || filesystem == "zfs"
                || is_network(&filesystem);
            let hidden = filesystem == "squashfs"
                || transient.iter().any(|t| path.starts_with(t.as_bytes()));
            if path != b"/" && (!real || hidden) {
                return None;
            }
            let mount = Mount {
                device: Some(without_user(&device)),
                filesystem,
                options: public_options(&options),
                size_bytes: None,
            };
            Some((path, mount))
        })
        .collect()
}

/// The kernel writes spaces, tabs, newlines and backslashes as `\040` and so on.
#[cfg(target_os = "linux")]
fn unescape(field: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    let mut i = 0;
    while i < field.len() {
        let octal = field
            .get(i + 1..i + 4)
            .filter(|_| field[i] == b'\\')
            .and_then(|d| u8::from_str_radix(std::str::from_utf8(d).ok()?, 8).ok());
        out.push(octal.unwrap_or(field[i]));
        i += if octal.is_some() { 4 } else { 1 };
    }
    out
}

/// Drop the options that carry user names, passwords or where they are kept.
#[cfg(target_os = "linux")]
fn public_options(options: &str) -> Vec<String> {
    const PRIVATE: [&str; 14] = [
        "user",
        "username",
        "pass",
        "password",
        "password2",
        "domain",
        "dom",
        "workgroup",
        "credentials",
        "cred",
        "secret",
        "secretfile",
        "name",
        "passwd_file",
    ];
    options
        .split(',')
        .filter(|o| !o.split_once('=').is_some_and(|(k, _)| PRIVATE.contains(&k)))
        .map(str::to_string)
        .collect()
}

/// `user@host:/path` and `//user:password@host/share` without the user.
#[cfg(any(unix, test))]
fn without_user(device: &str) -> String {
    if device.starts_with("/dev/") {
        return device.to_string();
    }
    let start = device.find("//").map_or(0, |i| i + 2);
    let end = device[start..]
        .find('/')
        .map_or(device.len(), |i| start + i);
    match device[start..end].rfind('@') {
        Some(at) => format!("{}{}", &device[..start], &device[start + at + 1..]),
        None => device.to_string(),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn collect(_: &mut Warnings) -> Result<BTreeMap<String, Mount>> {
    use sysinfo::{DiskRefreshKind, Disks};

    let kind = DiskRefreshKind::nothing().with_storage();
    let disks = Disks::new_with_refreshed_list_specifics(kind).map_err(|e| e.to_string())?;
    if disks.is_empty() {
        return Err("the system did not list its volumes".into());
    }
    Ok(disks
        .iter()
        .map(|disk| {
            let path = disk.mount_point();
            let mount = Mount {
                device: device(path),
                filesystem: disk.file_system().to_string_lossy().to_ascii_lowercase(),
                options: vec![if disk.is_read_only() { "ro" } else { "rw" }.into()],
                size_bytes: Some(disk.total_space()).filter(|n| *n > 0),
            };
            (path.to_string_lossy().into_owned(), mount)
        })
        .collect())
}

#[cfg(target_os = "macos")]
fn device(path: &std::path::Path) -> Option<String> {
    let name = rustix::fs::statfs(path).ok()?.f_mntfromname;
    let bytes: Vec<u8> = name
        .iter()
        .map(|c| *c as u8)
        .take_while(|b| *b != 0)
        .collect();
    Some(without_user(&String::from_utf8_lossy(&bytes)))
}

#[cfg(windows)]
fn device(_: &std::path::Path) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn keeps_real_filesystems() {
        let table = b"overlay / overlay rw,relatime 0 0\n\
            proc /proc proc rw 0 0\n\
            tmpfs /tmp tmpfs rw 0 0\n\
            /dev/sda1 /mnt/a\\040b xfs rw,relatime 0 0\n\
            /dev/sda2 /mnt/\xff ext4 ro 0 0\n\
            /dev/loop3 /snap/core/1 squashfs ro 0 0\n\
            overlay /var/lib/docker/overlay2/x/merged overlay rw 0 0\n\
            tank/home /home zfs rw 0 0\n\
            //nas/share /srv cifs rw,username=bob,domain=CORP,uid=0 0 0\n\
            bob@host:/data /data fuse.sshfs rw,user_id=0 0 0\n\
            short line\n";
        let mounts = parse_mounts(table);
        let paths: Vec<_> = mounts.iter().map(|(p, _)| p.as_slice()).collect();
        let expected: [&[u8]; 6] = [b"/", b"/mnt/a b", b"/mnt/\xff", b"/home", b"/srv", b"/data"];
        assert_eq!(paths, expected);
        assert_eq!(mounts[4].1.options, ["rw", "uid=0"]);
        assert_eq!(mounts[5].1.device.as_deref(), Some("host:/data"));
    }

    #[test]
    fn device_user_is_removed() {
        for (device, expected) in [
            ("//bob:p@ss@nas/share", "//nas/share"),
            (
                "https://bob@dav.example.com/x@y",
                "https://dav.example.com/x@y",
            ),
            ("nas:/export/a@b", "nas:/export/a@b"),
            ("tank/home@snap", "tank/home@snap"),
            ("/dev/disk1s1", "/dev/disk1s1"),
        ] {
            assert_eq!(without_user(device), expected);
        }
    }
}
