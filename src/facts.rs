//! The payload. This is the crate's contract: fields may be added, but renaming one or
//! changing what it means is a breaking change.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

macro_rules! facts {
    ($($(#[$meta:meta])* $name:ident { $($body:tt)* })*) => {$(
        $(#[$meta])*
        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        #[non_exhaustive]
        pub struct $name { $($body)* }
    )*};
}

facts! {
    /// Everything known about the system. A section that could not be read is omitted.
    Facts {
        #[serde(skip_serializing_if = "Option::is_none")]
        pub os: Option<Os>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub kernel: Option<Kernel>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub cpu: Option<Cpu>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub memory: Option<Memory>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub network: Option<Network>,
        /// Real local and network filesystems by mount point. Virtual, temporary and
        /// container filesystems are left out, except when mounted at `/`.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub mounts: Option<BTreeMap<String, Mount>>,
        /// Fixed physical disks by device name. Linux only for now.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub disks: Option<BTreeMap<String, Disk>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub hardware: Option<Hardware>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub system: Option<System>,
        /// Facts supplied by the administrator, see
        /// [`collect_with_custom`](crate::collect_with_custom). They serialize beside
        /// the sections above, whose names they cannot use.
        #[serde(flatten)]
        pub custom: serde_json::Map<String, serde_json::Value>,
    }

    /// The operating system or distribution.
    Os {
        /// `debian`, `redhat`, `suse`, `alpine`, `arch`, `gentoo`, `darwin` or `windows`.
        pub family: Option<String>,
        /// `ubuntu`, `rocky`, `macos`, `windows`...
        pub id: Option<String>,
        /// Related distributions, closest first (Linux).
        pub id_like: Vec<String>,
        pub name: Option<String>,
        /// Name and version for people. The only place Ubuntu shows its point release.
        pub pretty_name: Option<String>,
        /// `24.04`, `9.4`, `15.4.1`, `10.0.26200`.
        pub version: Option<String>,
        /// `24`, `9`, `15`; on Windows the product version, `11` or `2022`.
        pub version_major: Option<String>,
        /// `04`, `4`, `4`; null on Windows and where there is none.
        pub version_minor: Option<String>,
        /// `noble`, `Sequoia`; on Windows the feature update, `25H2`.
        pub codename: Option<String>,
    }

    Kernel {
        /// `linux`, `darwin` or `windows`.
        pub name: String,
        pub release: Option<String>,
        /// Machine architecture: `x86_64`, `aarch64`, `x86`, `arm` or the system's own name.
        pub arch: Option<String>,
    }

    Cpu {
        pub model: Option<String>,
        /// Null on macOS and Windows.
        pub sockets: Option<u32>,
        pub physical_cores: Option<u32>,
        pub logical_cores: Option<u32>,
    }

    Memory {
        pub total_bytes: u64,
        /// Null on macOS, which resizes swap as it runs.
        pub swap_total_bytes: Option<u64>,
    }

    Network {
        /// The short name, without a domain.
        pub hostname: Option<String>,
        pub domain: Option<String>,
        /// Null when the domain is unknown.
        pub fqdn: Option<String>,
        /// The address used for the default route.
        pub default_ipv4: Option<DefaultRoute>,
        pub default_ipv6: Option<DefaultRoute>,
        /// By name. Container and VM host-side interfaces are left out.
        pub interfaces: BTreeMap<String, Interface>,
    }

    DefaultRoute {
        pub interface: String,
        pub address: String,
        pub gateway: Option<String>,
    }

    Interface {
        /// `ethernet`, `wireless`, `loopback`, `tunnel`, `bridge`, `bond`, `vlan` or `other`.
        #[serde(rename = "type")]
        pub kind: String,
        pub mac: Option<String>,
        pub mtu: Option<u32>,
        pub ipv4: Vec<Address>,
        /// Without temporary (privacy) addresses.
        pub ipv6: Vec<Address>,
    }

    Address {
        pub address: String,
        pub prefix: u8,
    }

    Mount {
        pub device: Option<String>,
        pub filesystem: String,
        /// Without user names and credentials. Only `ro` or `rw` on macOS and Windows.
        pub options: Vec<String>,
        /// Null for network filesystems.
        pub size_bytes: Option<u64>,
    }

    Disk {
        pub model: Option<String>,
        pub size_bytes: u64,
        /// `ssd` or `hdd`, as the kernel reports it. Virtual disks often claim `hdd`.
        #[serde(rename = "type")]
        pub kind: Option<String>,
    }

    Hardware {
        pub manufacturer: Option<String>,
        pub product: Option<String>,
        pub serial_number: Option<String>,
        pub uuid: Option<String>,
        pub bios_version: Option<String>,
    }

    System {
        /// Seconds since the Unix epoch.
        pub boot_time: Option<u64>,
        /// `America/Los_Angeles`; on Windows its own name, `Pacific Standard Time`.
        pub timezone: Option<String>,
        /// `systemd`, `openrc`, `launchd` or `scm`. Null in most containers.
        pub service_manager: Option<String>,
        /// `apt`, `dnf`, `yum`, `microdnf`, `zypper`, `apk`, `pacman` or `brew`.
        pub package_manager: Option<String>,
        pub virtualization: Virtualization,
        /// `enforcing`, `permissive` or `disabled`. Linux only.
        pub selinux: Option<String>,
        /// Whether AppArmor is enabled. Linux only.
        pub apparmor: Option<bool>,
        /// Linux and Windows only.
        pub fips_enabled: Option<bool>,
    }

    Virtualization {
        /// `physical`, `vm` or `container`. Null when undetermined.
        pub kind: Option<String>,
        /// The name `systemd-detect-virt` uses: `kvm`, `vmware`, `microsoft`, `docker`...
        #[serde(rename = "type")]
        pub platform: Option<String>,
    }
}
