use crate::{Os, Result, Warnings};

#[cfg(target_os = "linux")]
pub fn collect(_: &mut Warnings) -> Result<Os> {
    use crate::util::read;
    let text = read("/etc/os-release")
        .or_else(|_| read("/usr/lib/os-release"))
        .map_err(|_| "no /etc/os-release or /usr/lib/os-release")?;
    Ok(parse_os_release(&text))
}

/// See os-release(5). Values are quoted like in a shell.
#[cfg(target_os = "linux")]
fn parse_os_release(text: &str) -> Os {
    let get = |name: &str| {
        let value = text
            .lines()
            .filter_map(|l| l.trim().split_once('='))
            .rfind(|(k, _)| *k == name)
            .map(|(_, v)| unquote(v))?;
        (!value.is_empty()).then_some(value)
    };
    let id = get("ID").unwrap_or_else(|| "linux".into());
    let id_like: Vec<String> = get("ID_LIKE")
        .map(|s| s.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default();
    let version = get("VERSION_ID").unwrap_or_else(|| "rolling".into());
    let (version_major, version_minor) = split_version(&version);
    let name = get("NAME").unwrap_or_else(|| "Linux".into());
    Os {
        family: family(&id, &id_like).unwrap_or(&id).to_string(),
        pretty_name: get("PRETTY_NAME").unwrap_or_else(|| name.clone()),
        name,
        id,
        id_like,
        version,
        version_major,
        version_minor,
        codename: get("VERSION_CODENAME"),
    }
}

#[cfg(target_os = "linux")]
fn unquote(value: &str) -> String {
    let value = value.trim();
    if let Some(inner) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        return inner.to_string();
    }
    let inner = value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(value);
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        out.extend(if c == '\\' { chars.next() } else { Some(c) });
    }
    out
}

#[cfg(target_os = "linux")]
fn family(id: &str, id_like: &[String]) -> Option<&'static str> {
    std::iter::once(id)
        .chain(id_like.iter().map(String::as_str))
        .find_map(|id| match id {
            "debian" | "ubuntu" | "raspbian" => Some("debian"),
            "rhel" | "fedora" | "centos" | "rocky" | "almalinux" | "ol" | "amzn" => Some("redhat"),
            "suse" | "sles" | "sled" => Some("suse"),
            id if id.starts_with("opensuse") => Some("suse"),
            "alpine" => Some("alpine"),
            "arch" => Some("arch"),
            "gentoo" => Some("gentoo"),
            _ => None,
        })
}

#[cfg(any(unix, test))]
fn split_version(version: &str) -> (String, Option<String>) {
    let mut parts = version.split('.');
    let major = parts.next().unwrap_or_default().to_string();
    let minor = parts.next().filter(|p| !p.is_empty());
    (major, minor.map(str::to_string))
}

#[cfg(target_os = "macos")]
pub fn collect(_: &mut Warnings) -> Result<Os> {
    let version = sysinfo::System::os_version().map_err(|e| e.to_string())?;
    Ok(macos(version))
}

#[cfg(any(target_os = "macos", test))]
fn macos(version: String) -> Os {
    let (version_major, version_minor) = split_version(&version);
    let release = match (version_major.as_str(), version_minor.as_deref()) {
        ("10", Some(minor)) => format!("10.{minor}"),
        (major, _) => major.to_string(),
    };
    let codename = include_str!("../data/macos_versions.txt")
        .lines()
        .filter_map(|l| l.split_once(' '))
        .find(|(k, _)| *k == release)
        .map(|(_, name)| name.to_string());
    Os {
        family: "darwin".into(),
        id: "macos".into(),
        id_like: vec![],
        name: "macOS".into(),
        pretty_name: format!("macOS {version}"),
        version,
        version_major,
        version_minor,
        codename,
    }
}

#[cfg(windows)]
const CURRENT_VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

/// `10.0.26200`
#[cfg(windows)]
pub fn windows_version() -> Option<String> {
    let key = windows_registry::LOCAL_MACHINE.open(CURRENT_VERSION).ok()?;
    let major = key.get_u32("CurrentMajorVersionNumber").ok()?;
    let minor = key.get_u32("CurrentMinorVersionNumber").ok()?;
    let build = key.get_string("CurrentBuildNumber").ok()?;
    Some(format!("{major}.{minor}.{build}"))
}

#[cfg(windows)]
pub fn collect(_: &mut Warnings) -> Result<Os> {
    use crate::util::registry;
    let product = registry(CURRENT_VERSION, "ProductName")
        .ok_or("no Windows version information in the registry")?;
    let version = windows_version().ok_or("no version number in the registry")?;
    let codename = registry(CURRENT_VERSION, "DisplayVersion");
    Ok(windows(&product, version, codename))
}

#[cfg(any(windows, test))]
fn windows(product: &str, version: String, codename: Option<String>) -> Os {
    let mut parts = version.rsplit('.');
    let build: u32 = parts.next().and_then(|b| b.parse().ok()).unwrap_or(0);
    // Windows 11 still calls itself Windows 10 in the registry.
    let product = if build >= 22000 {
        product.replacen("Windows 10", "Windows 11", 1)
    } else {
        product.to_string()
    };
    // "Windows 11 Pro", "Windows Server 2022 Standard"
    let version_major = product
        .split_whitespace()
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()))
        .or_else(|| version.split('.').next())
        .unwrap_or_default()
        .to_string();
    Os {
        family: "windows".into(),
        id: "windows".into(),
        id_like: vec![],
        name: "Windows".into(),
        pretty_name: product,
        version,
        version_major,
        version_minor: None,
        codename,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn os_release() {
        let os = parse_os_release(
            "PRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nNAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\n\
             VERSION_CODENAME=noble\nID=ubuntu\nID_LIKE=debian\n",
        );
        assert_eq!(os.family, "debian");
        assert_eq!(os.version, "24.04");
        assert_eq!(os.version_major, "24");
        assert_eq!(os.version_minor.as_deref(), Some("04"));
        assert_eq!(os.pretty_name, "Ubuntu 24.04.1 LTS");

        let os = parse_os_release("ID='rocky'\nID_LIKE=\"rhel centos fedora\"\nVERSION_ID=9.4");
        assert_eq!(os.id, "rocky");
        assert_eq!(os.family, "redhat");
        assert_eq!(os.id_like, ["rhel", "centos", "fedora"]);

        let os = parse_os_release("NAME=\"A \\\"B\\\"\"\n# ID=no\n");
        assert_eq!(os.id, "linux");
        assert_eq!(os.name, "A \"B\"");
        assert_eq!(os.family, "linux");
        assert_eq!(os.version, "rolling");
        assert_eq!(os.version_major, "rolling");
        assert_eq!(os.version_minor, None);

        let os = parse_os_release("ID=myos\nID_LIKE=other");
        assert_eq!(os.family, "myos");
    }

    #[test]
    fn macos_versions() {
        let os = macos("15.4.1".into());
        assert_eq!(os.version_major, "15");
        assert_eq!(os.version_minor.as_deref(), Some("4"));
        assert_eq!(os.codename.as_deref(), Some("Sequoia"));
        assert_eq!(
            macos("10.15.7".into()).codename.as_deref(),
            Some("Catalina")
        );
        assert_eq!(macos("99.0".into()).codename, None);
    }

    #[test]
    fn windows_versions() {
        let os = windows("Windows 10 Pro", "10.0.26200".into(), Some("25H2".into()));
        assert_eq!(os.pretty_name, "Windows 11 Pro");
        assert_eq!(os.version_major, "11");
        assert_eq!(os.codename.as_deref(), Some("25H2"));
        let os = windows("Windows 10 Pro", "10.0.19045".into(), None);
        assert_eq!(os.version_major, "10");
        let os = windows("Windows Server 2022 Standard", "10.0.20348".into(), None);
        assert_eq!(os.version_major, "2022");
    }
}
