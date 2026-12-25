# Changelog

## 0.2.0 (unreleased)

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
