use crate::{Kernel, Result, Warnings, util};

#[cfg(unix)]
pub fn collect(_: &mut Warnings) -> Result<Kernel> {
    let uname = rustix::system::uname();
    Ok(Kernel {
        name: uname.sysname().to_string_lossy().to_ascii_lowercase(),
        release: uname.release().to_string_lossy().into_owned(),
        arch: util::arch(&uname.machine().to_string_lossy()),
    })
}

#[cfg(windows)]
pub fn collect(_: &mut Warnings) -> Result<Kernel> {
    // The machine's architecture; the process sees its own in the environment.
    let arch = util::registry(
        r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
        "PROCESSOR_ARCHITECTURE",
    );
    Ok(Kernel {
        name: "windows".into(),
        release: crate::os::windows_version().ok_or("no version number in the registry")?,
        arch: util::arch(arch.as_deref().unwrap_or(std::env::consts::ARCH)),
    })
}
