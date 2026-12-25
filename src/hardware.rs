use crate::{Hardware, Result, Warnings};

#[cfg(target_os = "linux")]
pub fn collect(warnings: &mut Warnings) -> Result<Hardware> {
    linux(std::path::Path::new("/"), warnings)
}

/// Firmware tables on servers and PCs, or the device tree on small ARM boards.
#[cfg(target_os = "linux")]
pub fn linux(root: &std::path::Path, warnings: &mut Warnings) -> Result<Hardware> {
    use crate::util::{firmware_string, read};

    let dmi = root.join("sys/class/dmi/id");
    if dmi.exists() {
        let mut field = |fact: &str, file: &str| {
            let path = dmi.join(file);
            // Missing means the firmware does not say; unreadable means we are not root.
            if !path.exists() {
                return None;
            }
            match read(path) {
                Ok(s) => firmware_string(&s),
                Err(e) => {
                    warnings.add(&format!("hardware.{fact}"), e);
                    None
                }
            }
        };
        return Ok(Hardware {
            manufacturer: field("manufacturer", "sys_vendor"),
            product: field("product", "product_name"),
            serial_number: field("serial_number", "product_serial"),
            uuid: field("uuid", "product_uuid").map(|u| u.to_ascii_lowercase()),
            bios_version: field("bios_version", "bios_version"),
        });
    }

    let tree = root.join("proc/device-tree");
    let field = |file: &str| read(tree.join(file)).ok().and_then(|s| firmware_string(&s));
    match field("model") {
        Some(model) => Ok(Hardware {
            product: Some(model),
            serial_number: field("serial-number"),
            ..Hardware::default()
        }),
        None => Err("no firmware information in /sys/class/dmi or /proc/device-tree".into()),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn collect(warnings: &mut Warnings) -> Result<Hardware> {
    use crate::util::firmware_string;
    use sysinfo::Product;

    let mut field = |fact: &str, value: std::result::Result<String, sysinfo::Error>| match value {
        Ok(s) => firmware_string(&s),
        Err(e) => {
            warnings.add(&format!("hardware.{fact}"), e.to_string());
            None
        }
    };
    Ok(Hardware {
        manufacturer: field("manufacturer", Product::vendor_name()),
        product: field("product", Product::name()),
        serial_number: field("serial_number", Product::serial_number()),
        uuid: field("uuid", Product::uuid()).map(|u| u.to_ascii_lowercase()),
        #[cfg(windows)]
        bios_version: crate::util::registry(r"HARDWARE\DESCRIPTION\System\BIOS", "BIOSVersion"),
        #[cfg(not(windows))]
        bios_version: None,
    })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn dmi() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("sys/class/dmi/id");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("sys_vendor"), "Dell Inc.\n").unwrap();
        fs::write(
            dir.join("product_uuid"),
            "4C4C4544-0000-1000-8000-000000000001\n",
        )
        .unwrap();
        fs::write(dir.join("product_serial"), "Not Specified\n").unwrap();
        let hardware = linux(root.path(), &mut Warnings::default()).unwrap();
        assert_eq!(hardware.manufacturer.as_deref(), Some("Dell Inc."));
        assert_eq!(hardware.serial_number, None);
        assert_eq!(
            hardware.uuid.as_deref(),
            Some("4c4c4544-0000-1000-8000-000000000001")
        );
    }

    #[test]
    fn device_tree_or_nothing() {
        let root = tempfile::tempdir().unwrap();
        assert!(linux(root.path(), &mut Warnings::default()).is_err());
        let dir = root.path().join("proc/device-tree");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("model"), "Raspberry Pi 4 Model B\0").unwrap();
        let hardware = linux(root.path(), &mut Warnings::default()).unwrap();
        assert_eq!(hardware.product.as_deref(), Some("Raspberry Pi 4 Model B"));
    }
}
