use crate::{Cpu, Result, Warnings};

#[cfg(target_os = "linux")]
pub fn collect(warnings: &mut Warnings) -> Result<Cpu> {
    linux::collect(std::path::Path::new("/"), warnings)
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::util::read;
    use std::{collections::HashSet, fs, path::Path};

    pub fn collect(root: &Path, warnings: &mut Warnings) -> Result<Cpu> {
        let cpuinfo = read(root.join("proc/cpuinfo"))?;

        // Offline CPUs have no topology directory. CPUs sharing a core list the same siblings.
        let mut logical = 0;
        let mut cores = HashSet::new();
        let mut packages = HashSet::new();
        for cpu in fs::read_dir(root.join("sys/devices/system/cpu"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let topology = cpu.path().join("topology");
            if let Ok(siblings) = read(topology.join("thread_siblings_list")) {
                logical += 1;
                cores.insert(siblings);
                packages.extend(read(topology.join("physical_package_id")));
            }
        }
        if logical == 0 {
            warnings.add(
                "cpu",
                "no topology in /sys; sockets and physical cores unknown",
            );
            logical = fields(&cpuinfo, "processor").count();
        }
        if logical == 0 {
            return Err("no processors in /sys or /proc/cpuinfo".into());
        }
        // Some ARM systems report -1 for an unknown package.
        let sockets = packages.len() as u32;
        let known = |n: u32| (n > 0).then_some(n);
        Ok(Cpu {
            model: model(&cpuinfo),
            sockets: known(sockets).filter(|_| !packages.contains("-1")),
            physical_cores: known(cores.len() as u32),
            logical_cores: logical as u32,
        })
    }

    fn fields<'a>(cpuinfo: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
        cpuinfo
            .lines()
            .filter_map(|l| l.split_once(':'))
            .filter(move |(k, v)| k.trim() == name && !v.trim().is_empty())
            .map(|(_, v)| v.trim())
    }

    fn model(cpuinfo: &str) -> Option<String> {
        if let Some(name) = fields(cpuinfo, "model name").next() {
            return Some(name.to_string());
        }
        // ARM gives numbers only. Name the cores common in servers and small boards.
        let implementer = fields(cpuinfo, "CPU implementer").next()?;
        let part = fields(cpuinfo, "CPU part").next()?;
        let name = match (implementer, part) {
            ("0x41", "0xd03") => "Cortex-A53",
            ("0x41", "0xd08") => "Cortex-A72",
            ("0x41", "0xd0b") => "Cortex-A76",
            ("0x41", "0xd0c") => "Neoverse-N1",
            ("0x41", "0xd40") => "Neoverse-V1",
            ("0x41", "0xd49") => "Neoverse-N2",
            ("0x41", "0xd4f") => "Neoverse-V2",
            _ => return Some(format!("ARM implementer {implementer} part {part}")),
        };
        Some(format!("ARM {name}"))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn topology(root: &Path, cpu: u32, siblings: &str, package: &str) {
            let dir = root.join(format!("sys/devices/system/cpu/cpu{cpu}/topology"));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("thread_siblings_list"), siblings).unwrap();
            fs::write(dir.join("physical_package_id"), package).unwrap();
        }

        fn cpuinfo(text: &str) -> tempfile::TempDir {
            let root = tempfile::tempdir().unwrap();
            fs::create_dir_all(root.path().join("proc")).unwrap();
            fs::write(root.path().join("proc/cpuinfo"), text).unwrap();
            root
        }

        #[test]
        fn two_sockets_with_threads() {
            let root = cpuinfo("processor : 0\nmodel name\t: Intel(R) Xeon(R) Gold\n");
            for cpu in 0..8 {
                let core = cpu % 4;
                let package = if core < 2 { "0\n" } else { "1\n" };
                topology(root.path(), cpu, &format!("{core},{}\n", core + 4), package);
            }
            let cpu = collect(root.path(), &mut Warnings::default()).unwrap();
            assert_eq!(cpu.model.as_deref(), Some("Intel(R) Xeon(R) Gold"));
            assert_eq!(cpu.sockets, Some(2));
            assert_eq!(cpu.physical_cores, Some(4));
            assert_eq!(cpu.logical_cores, 8);
        }

        #[test]
        fn arm_with_unknown_package() {
            let root = cpuinfo("processor : 0\nCPU implementer : 0x41\nCPU part : 0xd0c\n");
            topology(root.path(), 0, "0", "-1");
            let cpu = collect(root.path(), &mut Warnings::default()).unwrap();
            assert_eq!(cpu.model.as_deref(), Some("ARM Neoverse-N1"));
            assert_eq!(cpu.sockets, None);
            assert_eq!(cpu.physical_cores, Some(1));
        }

        #[test]
        fn without_sysfs_only_logical_cores_are_known() {
            let root = cpuinfo("processor : 0\nprocessor : 1\n");
            let mut warnings = Warnings::default();
            let cpu = collect(root.path(), &mut warnings).unwrap();
            assert_eq!(cpu.logical_cores, 2);
            assert_eq!(cpu.physical_cores, None);
            assert_eq!(warnings.0.len(), 1);
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub fn collect(_: &mut Warnings) -> Result<Cpu> {
    let mut system = sysinfo::System::new().map_err(|e| e.to_string())?;
    system.refresh_cpu_list(sysinfo::CpuRefreshKind::nothing());
    let cpus = system.cpus();
    let first = cpus.first().ok_or("the system did not list its CPUs")?;
    Ok(Cpu {
        model: crate::util::firmware_string(first.brand()),
        sockets: None,
        physical_cores: sysinfo::System::physical_core_count()
            .ok()
            .map(|n| n as u32),
        logical_cores: cpus.len() as u32,
    })
}
