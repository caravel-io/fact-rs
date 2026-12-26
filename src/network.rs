use crate::{Address, DefaultRoute, Interface, Network, Result, Warnings};
use netdev::interface::types::InterfaceType;
use std::net::IpAddr;

pub fn collect(warnings: &mut Warnings) -> Result<Network> {
    let (hostname, domain) = names();
    let hostname = hostname.unwrap_or_else(|| {
        warnings.add("network.hostname", "the system has no host name");
        "localhost".into()
    });
    let fqdn = match &domain {
        Some(domain) => format!("{hostname}.{domain}"),
        None => hostname.clone(),
    };

    let all = netdev::get_interfaces();
    if all.is_empty() {
        warnings.add("network.interfaces", "the system did not list any");
    }
    Ok(Network {
        hostname,
        domain,
        fqdn,
        default_ipv4: default_route(&all, |i| {
            (
                i.ipv4.iter().map(|n| IpAddr::V4(n.addr())).collect(),
                i.gateway
                    .iter()
                    .flat_map(|g| &g.ipv4)
                    .map(|a| IpAddr::V4(*a))
                    .collect(),
            )
        }),
        default_ipv6: default_route(&all, |i| {
            (
                stable_ipv6(i).map(|n| IpAddr::V6(n.addr())).collect(),
                i.gateway
                    .iter()
                    .flat_map(|g| &g.ipv6)
                    .map(|a| IpAddr::V6(*a))
                    .collect(),
            )
        }),
        interfaces: all
            .iter()
            .filter(|i| !is_transient(&i.name))
            .map(|i| (name(i), interface(i)))
            .collect(),
    })
}

fn interface(i: &netdev::Interface) -> Interface {
    Interface {
        kind: kind(i).to_string(),
        mac: i
            .mac_addr
            .map(|m| m.to_string())
            .filter(|m| m != "00:00:00:00:00:00"),
        mtu: i.mtu,
        ipv4: i
            .ipv4
            .iter()
            .map(|n| Address {
                address: n.addr().to_string(),
                prefix: n.prefix_len(),
            })
            .collect(),
        ipv6: stable_ipv6(i)
            .map(|n| Address {
                address: n.addr().to_string(),
                prefix: n.prefix_len(),
            })
            .collect(),
    }
}

/// Windows calls interfaces by GUID and has a separate name for people.
fn name(i: &netdev::Interface) -> String {
    match &i.friendly_name {
        Some(name) if cfg!(windows) => name.clone(),
        _ => i.name.clone(),
    }
}

/// The host's end of container and virtual machine links.
fn is_transient(name: &str) -> bool {
    cfg!(target_os = "linux")
        && ["veth", "cali", "lxc", "vnet", "tap"]
            .iter()
            .any(|p| name.starts_with(p))
}

/// Everything but the temporary addresses that privacy extensions rotate.
fn stable_ipv6(i: &netdev::Interface) -> impl Iterator<Item = &netdev::ipnet::Ipv6Net> {
    i.ipv6.iter().enumerate().filter_map(|(n, net)| {
        let temporary = i.ipv6_addr_flags.get(n).is_some_and(|f| f.temporary);
        (!temporary).then_some(net)
    })
}

/// The interface holding the default route for one address family.
fn default_route(
    all: &[netdev::Interface],
    family: impl Fn(&netdev::Interface) -> (Vec<IpAddr>, Vec<IpAddr>),
) -> Option<DefaultRoute> {
    let mut candidates: Vec<_> = all.iter().collect();
    candidates.sort_by_key(|i| !i.default);
    candidates.into_iter().find_map(|i| {
        let (addresses, gateways) = family(i);
        // A default route without a gateway is normal on point-to-point links.
        if !i.default && gateways.is_empty() {
            return None;
        }
        let address = addresses.into_iter().find(|a| match a {
            IpAddr::V4(a) => !a.is_link_local() && !a.is_loopback(),
            IpAddr::V6(a) => !a.is_unicast_link_local() && !a.is_loopback(),
        })?;
        Some(DefaultRoute {
            interface: name(i),
            address: address.to_string(),
            gateway: gateways.first().map(IpAddr::to_string),
        })
    })
}

fn kind(i: &netdev::Interface) -> &'static str {
    #[cfg(target_os = "linux")]
    if let Some(kind) = linux_kind(&std::path::Path::new("/sys/class/net").join(&i.name)) {
        return kind;
    }
    if i.is_loopback() {
        return "loopback";
    }
    match i.if_type {
        InterfaceType::Ethernet
        | InterfaceType::FastEthernetT
        | InterfaceType::FastEthernetFx
        | InterfaceType::GigabitEthernet => "ethernet",
        InterfaceType::Wireless80211 => "wireless",
        InterfaceType::Loopback => "loopback",
        InterfaceType::Bridge => "bridge",
        InterfaceType::Tunnel | InterfaceType::Ppp => "tunnel",
        _ if i.is_tun() => "tunnel",
        _ => "other",
    }
}

/// Bridges, bonds and the like, which Linux otherwise reports as plain Ethernet.
#[cfg(target_os = "linux")]
fn linux_kind(dir: &std::path::Path) -> Option<&'static str> {
    let uevent = crate::util::read(dir.join("uevent")).unwrap_or_default();
    match uevent.lines().find_map(|l| l.strip_prefix("DEVTYPE=")) {
        Some("bridge") => Some("bridge"),
        Some("bond") => Some("bond"),
        Some("vlan") => Some("vlan"),
        Some("wlan") => Some("wireless"),
        Some("wireguard") => Some("tunnel"),
        _ if dir.join("tun_flags").exists() => Some("tunnel"),
        _ => None,
    }
}

/// The short host name and the DNS domain, without asking a DNS server.
#[cfg(unix)]
fn names() -> (Option<String>, Option<String>) {
    use crate::util::read;
    let node = rustix::system::uname()
        .nodename()
        .to_string_lossy()
        .into_owned();
    names_from(
        &node,
        &read("/etc/hosts").unwrap_or_default(),
        &read("/etc/resolv.conf").unwrap_or_default(),
    )
}

/// The domain is in the host name itself, or beside it in /etc/hosts, or the first one
/// resolv.conf searches.
#[cfg(unix)]
fn names_from(node: &str, hosts: &str, resolv: &str) -> (Option<String>, Option<String>) {
    let node = node.trim_end_matches('.');
    // Linux says "(none)" until a name is set.
    if node.is_empty() || node == "(none)" {
        return (None, None);
    }
    let Some((host, domain)) = node.split_once('.') else {
        let in_hosts = hosts.lines().find_map(|line| {
            let names = line.split('#').next()?.split_whitespace().skip(1);
            names
                .filter_map(|n| n.split_once('.'))
                .find(|(h, d)| *h == node && !d.starts_with("localdomain"))
                .map(|(_, d)| d)
        });
        let in_resolv = || {
            resolv.lines().rev().find_map(|line| {
                let mut words = line.split_whitespace();
                matches!(words.next()?, "search" | "domain").then(|| words.next())?
            })
        };
        let domain = in_hosts
            .or_else(in_resolv)
            .map(|d| d.trim_matches('.'))
            .filter(|d| !d.is_empty());
        return (Some(node.to_string()), domain.map(str::to_string));
    };
    (Some(host.to_string()), Some(domain.to_string()))
}

#[cfg(windows)]
fn names() -> (Option<String>, Option<String>) {
    use crate::util::registry;
    // The DNS settings, never the workgroup.
    const TCPIP: &str = r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters";
    let domain = registry(TCPIP, "Domain").or_else(|| registry(TCPIP, "DhcpDomain"));
    (registry(TCPIP, "Hostname"), domain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn host_and_domain() {
        let hosts =
            "127.0.0.1 localhost.localdomain localhost\n10.0.0.1 web01.example.com web01 # x\n";
        let resolv = "nameserver 10.0.0.2\nsearch corp.example.org example.org\n";
        for (node, hosts, resolv, expected) in [
            ("web01.a.example", hosts, resolv, Some("a.example")),
            ("web01", hosts, resolv, Some("example.com")),
            ("web02", hosts, resolv, Some("corp.example.org")),
            ("web02", hosts, "search .\n", None),
            ("web02", "", "", None),
        ] {
            let (host, domain) = names_from(node, hosts, resolv);
            assert_eq!(host.as_deref(), Some(&node[..5]));
            assert_eq!(domain.as_deref(), expected, "{node}");
        }
        assert_eq!(names_from("", "", ""), (None, None));
        assert_eq!(names_from("(none)", hosts, resolv), (None, None));
    }

    #[test]
    fn default_route_skips_link_local() {
        let mut eth0 = netdev::Interface::dummy();
        eth0.name = "eth0".into();
        eth0.ipv4 = vec!["10.0.0.5/24".parse().unwrap()];
        let mut eth1 = netdev::Interface::dummy();
        eth1.name = "eth1".into();
        eth1.default = true;
        eth1.ipv4 = vec![
            "169.254.1.1/16".parse().unwrap(),
            "10.1.0.5/24".parse().unwrap(),
        ];
        let route = default_route(&[eth0, eth1], |i| {
            (
                i.ipv4.iter().map(|n| IpAddr::V4(n.addr())).collect(),
                vec![],
            )
        })
        .unwrap();
        assert_eq!(
            (route.interface.as_str(), route.address.as_str()),
            ("eth1", "10.1.0.5")
        );
    }
}
