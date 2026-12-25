use crate::{Hardware, Result, System, Virtualization, Warnings};

#[cfg(target_os = "linux")]
pub fn collect(warnings: &mut Warnings) -> Result<System> {
    Ok(linux::collect(std::path::Path::new("/"), warnings))
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::util::read;
    use std::path::Path;

    pub fn collect(root: &Path, warnings: &mut Warnings) -> System {
        let exists = |path: &str| root.join(path).exists();
        let text = |path: &str| read(root.join(path)).ok();

        let boot_time = text("proc/stat").and_then(|stat| {
            let line = stat.lines().find_map(|l| l.strip_prefix("btime "))?;
            line.trim().parse().ok()
        });
        if boot_time.is_none() {
            warnings.add("system.boot_time", "no boot time in /proc/stat");
        }

        let service_manager = if exists("run/systemd/system") {
            Some("systemd")
        } else if exists("run/openrc") {
            Some("openrc")
        } else {
            None
        };

        // Most specific first: dnf systems also have a yum command.
        let package_manager = [
            ("apt-get", "apt"),
            ("dnf", "dnf"),
            ("microdnf", "microdnf"),
            ("yum", "yum"),
            ("zypper", "zypper"),
            ("pacman", "pacman"),
            ("apk", "apk"),
        ]
        .iter()
        .find(|(program, _)| {
            exists(&format!("usr/bin/{program}")) || exists(&format!("sbin/{program}"))
        })
        .map(|(_, name)| name.to_string());

        let selinux = match text("sys/fs/selinux/enforce").as_deref() {
            Some("1") => "enforcing",
            Some(_) => "permissive",
            None => "disabled",
        };

        System {
            boot_time,
            timezone: super::timezone(root),
            service_manager: service_manager.map(str::to_string),
            package_manager,
            virtualization: virtualization(root),
            selinux: Some(selinux.to_string()),
            apparmor: Some(text("sys/module/apparmor/parameters/enabled").as_deref() == Some("Y")),
            fips_enabled: Some(text("proc/sys/crypto/fips_enabled").as_deref() == Some("1")),
        }
    }

    fn virtualization(root: &Path) -> Virtualization {
        let exists = |path: &str| root.join(path).exists();
        let text = |path: &str| read(root.join(path)).unwrap_or_default();

        // systemd and most runtimes say what they are; Docker only leaves a marker file.
        let environ = text("proc/1/environ");
        let declared = environ
            .split('\0')
            .find_map(|v| v.strip_prefix("container="))
            .map(str::to_string)
            .or_else(|| read(root.join("run/systemd/container")).ok());
        if exists("run/.containerenv") {
            return virt("container", Some("podman"));
        } else if exists(".dockerenv") {
            return virt("container", Some("docker"));
        } else if exists("var/run/secrets/kubernetes.io") {
            return virt("container", Some("kubernetes"));
        } else if let Some(name) = declared.filter(|d| !d.is_empty()) {
            return virt("container", Some(name.as_str()).filter(|n| *n != "oci"));
        }

        if text("proc/sys/kernel/osrelease")
            .to_ascii_lowercase()
            .contains("microsoft")
        {
            return virt("vm", Some("wsl"));
        }
        let hardware = crate::hardware::linux(root, &mut Warnings::default()).ok();
        if let Some(found) = hardware.as_ref().and_then(super::from_hardware) {
            return found;
        }
        if text("sys/hypervisor/type") == "xen" {
            return virt("vm", Some("xen"));
        }
        if text("proc/device-tree/hypervisor/compatible").contains("kvm") {
            return virt("vm", Some("kvm"));
        }
        let hypervisor = text("proc/cpuinfo")
            .lines()
            .any(|l| l.starts_with("flags") && l.split_whitespace().any(|f| f == "hypervisor"));
        match hardware {
            _ if hypervisor => virt("vm", None),
            Some(_) => virt("physical", None),
            None => Virtualization::default(),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::{fs, os::unix::fs::symlink};

        fn root(files: &[(&str, &str)]) -> tempfile::TempDir {
            let root = tempfile::tempdir().unwrap();
            for (path, content) in files {
                let path = root.path().join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, content).unwrap();
            }
            root
        }

        fn virt_of(files: &[(&str, &str)]) -> (Option<String>, Option<String>) {
            let v = virtualization(root(files).path());
            (v.kind, v.platform)
        }

        #[test]
        fn a_server() {
            let root = root(&[
                ("proc/stat", "cpu 1 2\nbtime 1766600000\n"),
                ("run/systemd/system/x", ""),
                ("usr/bin/dnf", ""),
                ("usr/bin/yum", ""),
                ("sys/fs/selinux/enforce", "1"),
                ("proc/sys/crypto/fips_enabled", "1\n"),
            ]);
            fs::create_dir_all(root.path().join("etc")).unwrap();
            symlink(
                "../usr/share/zoneinfo/Europe/Oslo",
                root.path().join("etc/localtime"),
            )
            .unwrap();
            let mut warnings = Warnings::default();
            let system = collect(root.path(), &mut warnings);
            assert!(warnings.0.is_empty());
            assert_eq!(system.boot_time, Some(1766600000));
            assert_eq!(system.timezone.as_deref(), Some("Europe/Oslo"));
            assert_eq!(system.service_manager.as_deref(), Some("systemd"));
            assert_eq!(system.package_manager.as_deref(), Some("dnf"));
            assert_eq!(system.selinux.as_deref(), Some("enforcing"));
            assert_eq!(system.apparmor, Some(false));
            assert_eq!(system.fips_enabled, Some(true));
        }

        #[test]
        fn detects_virtualization() {
            let s = |s: &str| Some(s.to_string());
            let vendor = "sys/class/dmi/id/sys_vendor";
            assert_eq!(virt_of(&[]), (None, None));
            assert_eq!(
                virt_of(&[(".dockerenv", "")]),
                (s("container"), s("docker"))
            );
            assert_eq!(
                virt_of(&[("proc/1/environ", "A=b\0container=lxc\0")]),
                (s("container"), s("lxc"))
            );
            assert_eq!(virt_of(&[(vendor, "Dell Inc.")]), (s("physical"), None));
            assert_eq!(virt_of(&[(vendor, "VMware, Inc.")]), (s("vm"), s("vmware")));
            assert_eq!(
                virt_of(&[(vendor, "Acme"), ("proc/cpuinfo", "flags : fpu hypervisor")]),
                (s("vm"), None)
            );
        }
    }
}

fn virt(kind: &str, platform: Option<&str>) -> Virtualization {
    Virtualization {
        kind: Some(kind.to_string()),
        platform: platform.map(str::to_string),
    }
}

/// Recognise a virtual machine by the hardware it claims to be.
fn from_hardware(hardware: &Hardware) -> Option<Virtualization> {
    let vendor = hardware.manufacturer.as_deref().unwrap_or_default();
    let product = hardware.product.as_deref().unwrap_or_default();
    let platform = match (vendor, product) {
        // Bare-metal cloud instances
        ("Amazon EC2", p) if p.contains(".metal") => return Some(virt("physical", None)),
        ("Amazon EC2", _) => "amazon",
        (_, "Google Compute Engine") => "google",
        ("Microsoft Corporation", "Virtual Machine") => "microsoft",
        (v, _) if v.starts_with("VMware") => "vmware",
        ("innotek GmbH", _) | (_, "VirtualBox") => "oracle",
        ("Xen", _) => "xen",
        (v, _) if v.starts_with("Parallels") => "parallels",
        (_, p) if p.starts_with("VirtualMac") => "apple",
        ("Apple Inc.", p) if p.contains("Virtualization") => "apple",
        (_, "KVM" | "KVM Virtual Machine" | "RHEV Hypervisor") => "kvm",
        ("QEMU", _) => "qemu",
        _ => return None,
    };
    Some(virt("vm", Some(platform)))
}

/// `/etc/localtime` links into the zoneinfo directory; without it the zone is UTC.
#[cfg(unix)]
fn timezone(root: &std::path::Path) -> Option<String> {
    let localtime = root.join("etc/localtime");
    if let Ok(target) = std::fs::read_link(&localtime) {
        let target = target.to_string_lossy();
        if let Some((_, zone)) = target.split_once("zoneinfo/") {
            return Some(zone.to_string());
        }
    }
    let named = crate::util::read(root.join("etc/timezone")).ok();
    named
        .filter(|z| !z.is_empty())
        .or_else(|| (!localtime.exists()).then(|| "UTC".to_string()))
}

#[cfg(not(target_os = "linux"))]
pub fn collect(warnings: &mut Warnings) -> Result<System> {
    let boot_time = sysinfo::System::boot_time()
        .map_err(|e| warnings.add("system.boot_time", e.to_string()))
        .ok();
    // Its warnings are already reported by the hardware section.
    let virtualization = crate::hardware::collect(&mut Warnings::default())
        .ok()
        .map(|h| from_hardware(&h).unwrap_or_else(|| virt("physical", None)))
        .unwrap_or_default();
    Ok(System {
        boot_time,
        virtualization,
        ..platform()
    })
}

#[cfg(target_os = "macos")]
fn platform() -> System {
    let brew = ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"]
        .iter()
        .any(|p| std::path::Path::new(p).exists());
    System {
        timezone: timezone(std::path::Path::new("/")),
        service_manager: Some("launchd".into()),
        package_manager: brew.then(|| "brew".into()),
        ..System::default()
    }
}

#[cfg(windows)]
fn platform() -> System {
    let control = r"SYSTEM\CurrentControlSet\Control";
    let fips = windows_registry::LOCAL_MACHINE
        .open(format!(r"{control}\Lsa\FipsAlgorithmPolicy"))
        .and_then(|key| key.get_u32("Enabled"));
    System {
        timezone: crate::util::registry(
            &format!(r"{control}\TimeZoneInformation"),
            "TimeZoneKeyName",
        ),
        service_manager: Some("scm".into()),
        fips_enabled: Some(fips.is_ok_and(|n| n != 0)),
        ..System::default()
    }
}
