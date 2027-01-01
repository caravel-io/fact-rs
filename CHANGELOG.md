# Changelog

## 0.3.2 (2027-01-01)

- A custom fact that is a link is read or run by its real path, which is the one that was checked. Somebody
  who could change the link was able to swap the program in between.

## 0.3.1 (2026-12-26)

A warning now means that something is wrong. These are silent:

- `disks` on macOS and Windows. It is empty there; it was missing.
- `hardware` on systems without firmware information, such as containers. Its values are null;
  the section was missing.
- Hardware values and mount sizes that only root can read.
- A CPU topology that a container hides.

## 0.3.0 (2026-12-26)

These are no longer optional, so they are never null:

- `network.hostname`: `localhost` if the system has no name.
- `network.fqdn`: the host name alone if the domain is unknown. It was null.
- `os.family`: the distribution's `id` if it belongs to no known family. It was null.
- `os.version` and `os.version_major`: `rolling` for distributions without a version. They
  were null.
- `kernel.release` and `system.boot_time`: their section is omitted if they cannot be read.
- `system.selinux` is `disabled`, and `apparmor` and `fips_enabled` are false, on systems
  without them. They were null.

## 0.2.1 (2026-12-25)

No changes to the facts or the API.

- `factrs` no longer panics when standard error is closed.
- An internal failure while reading a custom fact file is a warning instead of a panic.
- Unsafe code is forbidden, and lints reject `unwrap` and similar outside tests.

## 0.2.0 (2026-12-25)

A new payload and API. Nothing from 0.1 is kept for compatibility.

- `collect()` replaces `build()`, `display()` and `run()`. It returns typed `Facts` and a
  list of warnings, and cannot fail. `Collector`, `components` and `filesystem` are gone.
- The same keys on Linux, macOS and Windows. A section that cannot be read is omitted
  with a warning; a single unknown value is null.
- No external programs are run (`ip`, `sysctl`, `ifconfig`, `mount`, PowerShell).
- New: OS family and version parts, default routes, every address of an interface,
  physical disks (Linux), mount sizes, hardware identity, time zone, service and package
  manager, virtualization, SELinux, AppArmor and FIPS.
- Custom facts: `collect_with_custom()` and `factrs --custom DIR` read YAML and JSON files
  from one or more directories, and run programs that print either.
- The optional `schema` feature implements `schemars::JsonSchema` for the facts.
- `uptime` is replaced by `system.boot_time`. Virtual and container mounts are left out.
- `factrs` prints warnings to standard error. `--debug` is gone; `--pretty` is new.
- The license is now Apache-2.0. Rust 1.95 or later is required.
