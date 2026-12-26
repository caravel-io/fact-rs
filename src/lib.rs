//! Facts about the system: mostly static information worth automating or taking
//! inventory against, in the same shape on Linux, macOS and Windows.
//!
//! ```
//! let collected = fact_rs::collect();
//! for warning in &collected.warnings {
//!     eprintln!("warning: {warning}");
//! }
//! println!("{}", serde_json::to_string_pretty(&collected.facts).unwrap());
//! ```
//!
//! Collecting never fails. A section that cannot be read is omitted (`None`) and a
//! single value that cannot be read is null; [`Collected::warnings`] says why. What every
//! system has, such as a host name, is never null. A value that does not apply to the system,
//! such as swap on macOS, or that only root can read, is null without a warning. A warning
//! means that something is wrong. No external programs are run and no network requests are made.
//!
//! Run as root (or an administrator) for complete results: Linux only lets root read
//! hardware serial numbers.

// Failures must be warnings or errors, not panics. Tests are free to panic.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::print_stdout,
        clippy::print_stderr
    )
)]

mod cpu;
mod custom;
mod disks;
mod facts;
mod hardware;
mod kernel;
mod memory;
mod mounts;
mod network;
mod os;
mod system;
mod util;

pub use facts::*;

use std::sync::{Mutex, PoisonError};

/// The result of [`collect`].
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct Collected {
    pub facts: Facts,
    /// What could not be read, sorted by fact.
    pub warnings: Vec<Warning>,
}

/// A fact that could not be read.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct Warning {
    /// A section (`network`), a value inside one (`hardware.serial_number`) or the path
    /// of a custom fact file.
    pub fact: String,
    pub message: String,
}

impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}: {}", self.fact, self.message)
    }
}

/// Warnings gathered while reading one section.
#[derive(Default)]
struct Warnings(Vec<Warning>);

impl Warnings {
    fn add(&mut self, fact: &str, message: impl Into<String>) {
        self.0.push(Warning {
            fact: fact.to_string(),
            message: message.into(),
        });
    }
}

/// Why a whole section could not be read.
type Result<T> = std::result::Result<T, String>;

/// Gather all facts, reading the sections in parallel.
pub fn collect() -> Collected {
    let mut facts = Facts::default();
    let warnings = Mutex::new(vec![]);

    fn fill<T>(
        section: &mut Option<T>,
        name: &str,
        all: &Mutex<Vec<Warning>>,
        read: fn(&mut Warnings) -> Result<T>,
    ) {
        let mut warnings = Warnings::default();
        match read(&mut warnings) {
            Ok(value) => *section = Some(value),
            Err(message) => warnings.add(name, message),
        }
        all.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(warnings.0);
    }

    rayon::scope(|s| {
        s.spawn(|_| fill(&mut facts.os, "os", &warnings, os::collect));
        s.spawn(|_| fill(&mut facts.kernel, "kernel", &warnings, kernel::collect));
        s.spawn(|_| fill(&mut facts.cpu, "cpu", &warnings, cpu::collect));
        s.spawn(|_| fill(&mut facts.memory, "memory", &warnings, memory::collect));
        s.spawn(|_| fill(&mut facts.network, "network", &warnings, network::collect));
        s.spawn(|_| fill(&mut facts.mounts, "mounts", &warnings, mounts::collect));
        s.spawn(|_| fill(&mut facts.disks, "disks", &warnings, disks::collect));
        s.spawn(|_| {
            fill(
                &mut facts.hardware,
                "hardware",
                &warnings,
                hardware::collect,
            )
        });
        s.spawn(|_| fill(&mut facts.system, "system", &warnings, system::collect));
    });

    let mut warnings = warnings
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    warnings.sort();
    Collected { facts, warnings }
}

/// Gather all facts plus the custom ones in `dirs`, which end up in [`Facts::custom`]
/// and beside the built-in sections in the serialized facts.
///
/// Each file in these directories holds one mapping of facts, and the file name does not matter:
///
/// - `.yaml`, `.yml`, `.json` and `.jsonc` files are read. JSON may have comments and
///   trailing commas.
/// - Other executable files are run, all at once and for at most ten seconds, and must
///   print YAML or JSON. On Windows these are `.exe`, `.com`, `.bat`, `.cmd` and `.ps1`.
///
/// These files are skipped with a warning:
///
/// - one that fails, takes too long or does not hold valid facts;
/// - one that sets the name of a built-in section, even one missing on this system;
/// - one that someone other than root or the current user could change. This is **not**
///   checked on Windows.
///
/// Later directories override earlier ones. If two files in one directory set the same
/// fact, the last by name wins, with a warning. A missing directory holds no custom facts.
///
/// ```
/// let collected = fact_rs::collect_with_custom(&["/etc/site/facts.d", "/etc/team/facts.d"]);
/// ```
pub fn collect_with_custom(dirs: &[impl AsRef<std::path::Path>]) -> Collected {
    let dirs: Vec<_> = dirs.iter().map(|d| d.as_ref()).collect();
    let (mut collected, (custom, warnings)) = rayon::join(collect, || custom::collect(&dirs));
    collected.facts.custom = custom;
    collected.warnings.extend(warnings.0);
    collected.warnings.sort();
    collected
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs on every platform in CI: the parts any machine must have.
    #[test]
    fn collects_this_machine() {
        let Collected { facts, warnings } = collect();
        eprintln!("{}", serde_json::to_string_pretty(&facts).unwrap());
        eprintln!("{warnings:#?}");

        let os = facts.os.as_ref().expect("os");
        assert!(!os.id.is_empty() && !os.pretty_name.is_empty());
        let kernel = facts.kernel.as_ref().expect("kernel");
        assert!(["linux", "darwin", "windows"].contains(&kernel.name.as_str()));
        assert!(["x86_64", "aarch64"].contains(&kernel.arch.as_str()));
        assert!(facts.cpu.as_ref().expect("cpu").logical_cores > 0);
        assert!(facts.memory.as_ref().expect("memory").total_bytes > 1 << 26);
        let network = facts.network.as_ref().expect("network");
        assert!(!network.hostname.is_empty() && network.fqdn.starts_with(&network.hostname));
        assert!(!os.family.is_empty() && !os.version_major.is_empty());
        assert!(!network.interfaces.is_empty());
        assert!(!facts.mounts.as_ref().expect("mounts").is_empty());
        assert!(facts.system.as_ref().expect("system").boot_time > 1_000_000_000);

        let json = serde_json::to_string(&facts).unwrap();
        assert_eq!(serde_json::from_str::<Facts>(&json).unwrap(), facts);
    }

    #[test]
    fn omits_missing_sections_but_keeps_null_values() {
        let facts = Facts {
            system: Some(System::default()),
            ..Facts::default()
        };
        let json = serde_json::to_value(&facts).unwrap();
        assert!(json.get("network").is_none());
        assert!(json["system"].as_object().unwrap()["timezone"].is_null());
    }
}
