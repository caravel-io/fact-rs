use crate::{Disk, Result, Warnings};
use std::collections::BTreeMap;

#[cfg(target_os = "linux")]
pub fn collect(_: &mut Warnings) -> Result<BTreeMap<String, Disk>> {
    linux(std::path::Path::new("/sys/block"))
}

/// macOS only lists its disks through `unsafe` functions or external programs.
#[cfg(not(target_os = "linux"))]
pub fn collect(_: &mut Warnings) -> Result<BTreeMap<String, Disk>> {
    Ok(BTreeMap::new())
}

#[cfg(target_os = "linux")]
fn linux(sys_block: &std::path::Path) -> Result<BTreeMap<String, Disk>> {
    use crate::util::{firmware_string, read};

    let mut disks = BTreeMap::new();
    let entries = std::fs::read_dir(sys_block).map_err(|e| format!("reading /sys/block: {e}"))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let is = |file: &str, value: &str| read(path.join(file)).is_ok_and(|v| v == value);
        // Loop, RAM, LVM and RAID devices have no underlying device of their own.
        if !path.join("device").exists()
            || is("removable", "1")
            || is("hidden", "1")
            || ["sr", "fd", "nbd"].iter().any(|p| name.starts_with(p))
            || (name.starts_with("mmcblk") && (name.contains("boot") || name.contains("rpmb")))
        {
            continue;
        }
        // Always in 512-byte units, whatever the disk's sector size.
        let sectors: u64 = read(path.join("size"))
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if sectors == 0 {
            continue;
        }
        let kind = match read(path.join("queue/rotational")).as_deref() {
            Ok("0") => Some("ssd".to_string()),
            Ok("1") => Some("hdd".to_string()),
            _ => None,
        };
        let model = read(path.join("device/model")).or_else(|_| read(path.join("device/name")));
        disks.insert(
            name,
            Disk {
                model: model.ok().and_then(|m| firmware_string(&m)),
                size_bytes: sectors * 512,
                kind,
            },
        );
    }
    Ok(disks)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_fixed_physical_disks() {
        let root = tempfile::tempdir().unwrap();
        let disk = |name: &str, physical: bool, removable: &str| {
            let dir = root.path().join(name);
            fs::create_dir_all(dir.join("queue")).unwrap();
            fs::write(dir.join("size"), "2048\n").unwrap();
            fs::write(dir.join("removable"), removable).unwrap();
            fs::write(dir.join("queue/rotational"), "0\n").unwrap();
            if physical {
                fs::create_dir(dir.join("device")).unwrap();
                fs::write(dir.join("device/model"), "Fast Disk   \n").unwrap();
            }
        };
        disk("nvme0n1", true, "0\n");
        disk("sdb", true, "1\n");
        disk("sr0", true, "0\n");
        disk("dm-0", false, "0\n");

        let disks = linux(root.path()).unwrap();
        assert_eq!(disks.keys().collect::<Vec<_>>(), ["nvme0n1"]);
        assert_eq!(
            disks["nvme0n1"],
            Disk {
                model: Some("Fast Disk".into()),
                size_bytes: 1 << 20,
                kind: Some("ssd".into())
            }
        );
    }
}
