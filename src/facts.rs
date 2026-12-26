//! The payload. This is the crate's contract: fields may be added, but renaming one or
//! changing what it means is a breaking change.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

macro_rules! facts {
    ($($(#[$meta:meta])* $name:ident { $($body:tt)* })*) => {$(
        $(#[$meta])*
        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[serde(default)]
        #[non_exhaustive]
        pub struct $name { $($body)* }
    )*};
}

facts! {
    /// Everything known about the system. A section that could not be read is omitted.
    Facts {
        /// The operating system or distribution.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub os: Option<Os>,
        /// The running kernel.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub kernel: Option<Kernel>,
        /// The processors.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub cpu: Option<Cpu>,
        /// Installed memory.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub memory: Option<Memory>,
        /// Names, addresses and interfaces.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub network: Option<Network>,
        /// Real local and network filesystems by mount point. Virtual, temporary and
        /// container filesystems are left out, except when mounted at `/`.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub mounts: Option<BTreeMap<String, Mount>>,
        /// Fixed physical disks by device name. Linux only: empty on other systems.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub disks: Option<BTreeMap<String, Disk>>,
        /// What the firmware says about the machine.
        #[serde(skip_serializing_if = "Option::is_none")]
        pub hardware: Option<Hardware>,
        /// How the system is set up and managed.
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
        /// `debian`, `redhat`, `suse`, `alpine`, `arch`, `gentoo`, `darwin` or `windows`; for
        /// any other distribution its `id`.
        pub family: String,
        /// `ubuntu`, `rocky`, `macos`, `windows`...
        pub id: String,
        /// Related distributions, closest first (Linux).
        pub id_like: Vec<String>,
        /// `Ubuntu`, `Rocky Linux`, `macOS`, `Windows`.
        pub name: String,
        /// Name and version for people. The only place Ubuntu shows its point release.
        pub pretty_name: String,
        /// `24.04`, `9.4`, `15.4.1`, `10.0.26200`; `rolling` for distributions without one.
        pub version: String,
        /// `24`, `9`, `15`; on Windows the product version, `11` or `2022`. `rolling` like
        /// `version`.
        pub version_major: String,
        /// `04`, `4`, `4`; null on Windows and where there is none.
        pub version_minor: Option<String>,
        /// `noble`, `Sequoia`; on Windows the feature update, `25H2`.
        pub codename: Option<String>,
    }

    /// The running kernel.
    Kernel {
        /// `linux`, `darwin` or `windows`.
        pub name: String,
        /// `6.8.0-45-generic`, `25.6.0`, `10.0.26100`.
        pub release: String,
        /// Machine architecture: `x86_64`, `aarch64`, `x86`, `arm` or the system's own name.
        pub arch: String,
    }

    /// The processors.
    Cpu {
        /// As the processor names itself.
        pub model: Option<String>,
        /// Null on macOS and Windows.
        pub sockets: Option<u32>,
        /// Cores in all sockets.
        pub physical_cores: Option<u32>,
        /// Hardware threads the system can use.
        pub logical_cores: u32,
    }

    /// Installed memory.
    Memory {
        /// Memory the kernel can use, slightly less than is installed.
        pub total_bytes: u64,
        /// Null on macOS, which resizes swap as it runs.
        pub swap_total_bytes: Option<u64>,
    }

    /// Names, addresses and interfaces.
    Network {
        /// The short name, without a domain. `localhost` if the system has no name.
        pub hostname: String,
        /// The DNS domain, from the host name, `/etc/hosts` or `/etc/resolv.conf`.
        pub domain: Option<String>,
        /// The host name with the domain, or alone when the domain is unknown.
        pub fqdn: String,
        /// The address used for the default route.
        pub default_ipv4: Option<DefaultRoute>,
        /// The same for IPv6.
        pub default_ipv6: Option<DefaultRoute>,
        /// By name. Container and VM host-side interfaces are left out.
        pub interfaces: BTreeMap<String, Interface>,
    }

    /// Where traffic to other networks goes.
    DefaultRoute {
        /// Name of the interface.
        pub interface: String,
        /// The address of this machine on that interface.
        pub address: String,
        /// Null on links that need none.
        pub gateway: Option<String>,
    }

    /// A network interface.
    Interface {
        /// `ethernet`, `wireless`, `loopback`, `tunnel`, `bridge`, `bond`, `vlan` or `other`.
        #[serde(rename = "type")]
        pub kind: String,
        /// Null for interfaces without one.
        pub mac: Option<String>,
        /// Largest packet in bytes.
        pub mtu: Option<u32>,
        /// Every IPv4 address, the main one first.
        pub ipv4: Vec<Address>,
        /// Without temporary (privacy) addresses.
        pub ipv6: Vec<Address>,
    }

    /// An address of an interface.
    Address {
        /// The address without its prefix.
        pub address: String,
        /// Network prefix length, such as 24.
        pub prefix: u8,
    }

    /// A mounted filesystem.
    Mount {
        /// What is mounted. Null on Windows.
        pub device: Option<String>,
        /// `ext4`, `xfs`, `apfs`, `ntfs`, `nfs4`...
        pub filesystem: String,
        /// Without user names and credentials. Only `ro` or `rw` on macOS and Windows.
        pub options: Vec<String>,
        /// Null for network filesystems.
        pub size_bytes: Option<u64>,
    }

    /// A physical disk.
    Disk {
        /// Null for most virtual disks.
        pub model: Option<String>,
        /// Capacity of the disk.
        pub size_bytes: u64,
        /// `ssd` or `hdd`, as the kernel reports it. Virtual disks often claim `hdd`.
        #[serde(rename = "type")]
        pub kind: Option<String>,
    }

    /// What the firmware says about the machine.
    Hardware {
        /// `Dell Inc.`, `Apple Inc.`, `QEMU`.
        pub manufacturer: Option<String>,
        /// The model of the machine.
        pub product: Option<String>,
        /// Needs root on Linux.
        pub serial_number: Option<String>,
        /// The firmware's identifier for the machine, in lower case. Needs root on Linux.
        pub uuid: Option<String>,
        /// Null on macOS.
        pub bios_version: Option<String>,
    }

    /// How the system is set up and managed.
    System {
        /// Seconds since the Unix epoch.
        pub boot_time: u64,
        /// `America/Los_Angeles`; on Windows its own name, `Pacific Standard Time`.
        pub timezone: Option<String>,
        /// `systemd`, `openrc`, `launchd` or `scm`. Null in most containers.
        pub service_manager: Option<String>,
        /// `apt`, `dnf`, `yum`, `microdnf`, `zypper`, `apk`, `pacman` or `brew`.
        pub package_manager: Option<String>,
        /// Whether this is a physical machine, a virtual machine or a container.
        pub virtualization: Virtualization,
        /// `enforcing`, `permissive` or `disabled`, as it is on systems without it.
        pub selinux: String,
        /// Whether AppArmor is enabled.
        pub apparmor: bool,
        /// Whether the system is in FIPS mode. False on macOS, which has no such mode.
        pub fips_enabled: bool,
    }

    /// What the system runs on.
    Virtualization {
        /// `physical`, `vm` or `container`. Null when undetermined.
        pub kind: Option<String>,
        /// The name `systemd-detect-virt` uses: `kvm`, `vmware`, `microsoft`, `docker`...
        #[serde(rename = "type")]
        pub platform: Option<String>,
    }
}
