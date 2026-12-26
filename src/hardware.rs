use crate::{Hardware, Result, Warnings};

#[cfg(target_os = "linux")]
pub fn collect(_: &mut Warnings) -> Result<Hardware> {
    // Containers and some virtual machines have no firmware to ask.
    Ok(linux(std::path::Path::new("/")).unwrap_or_default())
}

/// Firmware tables on servers and PCs, or the device tree on small ARM boards.
#[cfg(target_os = "linux")]
pub fn linux(root: &std::path::Path) -> Option<Hardware> {
    use crate::util::{firmware_string, read};

    let dmi = root.join("sys/class/dmi/id");
    if dmi.exists() {
        // Missing means the firmware does not say; unreadable means we are not root.
        let field = |file: &str| read(dmi.join(file)).ok().and_then(|s| firmware_string(&s));
        return Some(Hardware {
            manufacturer: field("sys_vendor"),
            product: field("product_name"),
            serial_number: field("product_serial"),
            uuid: field("product_uuid").map(|u| u.to_ascii_lowercase()),
            bios_version: field("bios_version"),
        });
    }

    let tree = root.join("proc/device-tree");
    let field = |file: &str| read(tree.join(file)).ok().and_then(|s| firmware_string(&s));
    Some(Hardware {
        product: Some(field("model")?),
        serial_number: field("serial-number"),
        ..Hardware::default()
    })
}

#[cfg(not(target_os = "linux"))]
pub fn collect(_: &mut Warnings) -> Result<Hardware> {
    use crate::util::firmware_string;
    use sysinfo::Product;

    // An error means that the firmware does not say.
    let field = |value: std::result::Result<String, sysinfo::Error>| {
        value.ok().and_then(|s| firmware_string(&s))
    };
    Ok(Hardware {
        manufacturer: field(Product::vendor_name()),
        product: field(Product::name()),
        serial_number: field(Product::serial_number()),
        uuid: field(Product::uuid()).map(|u| u.to_ascii_lowercase()),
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
        let hardware = linux(root.path()).unwrap();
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
        assert_eq!(linux(root.path()), None);
        let dir = root.path().join("proc/device-tree");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("model"), "Raspberry Pi 4 Model B\0").unwrap();
        let hardware = linux(root.path()).unwrap();
        assert_eq!(hardware.product.as_deref(), Some("Raspberry Pi 4 Model B"));
    }
}
