use crate::{Memory, Result, Warnings};

#[cfg(target_os = "linux")]
pub fn collect(_: &mut Warnings) -> Result<Memory> {
    parse_meminfo(&crate::util::read("/proc/meminfo")?)
}

#[cfg(target_os = "linux")]
fn parse_meminfo(meminfo: &str) -> Result<Memory> {
    let bytes = |field: &str| {
        let line = meminfo.lines().find_map(|l| l.strip_prefix(field))?;
        let kib: u64 = line.split_whitespace().next()?.parse().ok()?;
        Some(kib * 1024)
    };
    Ok(Memory {
        total_bytes: bytes("MemTotal:").ok_or("no MemTotal in /proc/meminfo")?,
        swap_total_bytes: bytes("SwapTotal:"),
    })
}

#[cfg(not(target_os = "linux"))]
pub fn collect(_: &mut Warnings) -> Result<Memory> {
    let mut system = sysinfo::System::new().map_err(|e| e.to_string())?;
    system.refresh_memory();
    match system.total_memory() {
        0 => Err("the system did not report its memory".into()),
        total_bytes => Ok(Memory {
            total_bytes,
            swap_total_bytes: cfg!(windows).then(|| system.total_swap()),
        }),
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn meminfo() {
        let memory =
            parse_meminfo("MemTotal:       16384 kB\nMemFree: 1 kB\nSwapTotal:  0 kB\n").unwrap();
        assert_eq!(memory.total_bytes, 16 << 20);
        assert_eq!(memory.swap_total_bytes, Some(0));
        assert!(parse_meminfo("SwapTotal: 0 kB").is_err());
    }
}
