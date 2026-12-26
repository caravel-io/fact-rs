# fact-rs

System facts, shipped to your door!

`fact-rs` gathers mostly static facts about a system, the kind you would automate or take
inventory against, in the same shape on Linux, macOS and Windows. It is used by
Caravel, and works in any Rust project or through
the `factrs` command.

It runs no external programs and makes no network requests.

## Usage

```sh
factrs --pretty
```

```rust
let collected = fact_rs::collect();
for warning in &collected.warnings {
    eprintln!("warning: {warning}");
}
println!("{:?}", collected.facts.os);
```

Library users can drop the command-line dependencies with `default-features = false`.
Run as root or an administrator for complete results.

## Facts

| Section | Contents |
|---|---|
| `os` | `family`, `id`, `id_like`, `name`, `pretty_name`, `version`, `version_major`, `version_minor`, `codename` |
| `kernel` | `name`, `release`, `arch` |
| `cpu` | `model`, `sockets`, `physical_cores`, `logical_cores` |
| `memory` | `total_bytes`, `swap_total_bytes` |
| `network` | `hostname`, `domain`, `fqdn`, `default_ipv4` and `default_ipv6` (`interface`, `address`, `gateway`), `interfaces` by name (`type`, `mac`, `mtu`, `ipv4`, `ipv6`) |
| `mounts` | by path: `device`, `filesystem`, `options`, `size_bytes` |
| `disks` | by name: `model`, `size_bytes`, `type` |
| `hardware` | `manufacturer`, `product`, `serial_number`, `uuid`, `bios_version` |
| `system` | `boot_time`, `timezone`, `service_manager`, `package_manager`, `virtualization` (`kind`, `type`), `selinux`, `apparmor`, `fips_enabled` |

`src/facts.rs` describes each value.

- A section that cannot be read is omitted, with a warning.
- What every system has is never `null`: all of `os` except `version_minor` and `codename`, all of
  `kernel`, `network.hostname` and `fqdn`, `system.boot_time`, `selinux`, `apparmor` and
  `fips_enabled`. If one cannot be read, its section is omitted.
- Any other value that cannot be read, or does not apply to the system, is `null`.
- Only on Linux: `disks`, which is empty elsewhere, and `cpu.sockets`. Swap is null on
  macOS, which resizes it constantly.
- Values that change all the time, such as free memory and load, are left out on purpose.
- User names and passwords are removed from mount options and devices. Hardware serial
  numbers, MAC addresses and IP addresses are included.

## Custom facts

`fact_rs::collect_with_custom(&[dir])` and `factrs --custom DIR` add your own facts beside
the built-in sections. Both take several directories: `factrs --custom DIR1 --custom DIR2`.
Each file in a directory holds one mapping:

```yaml
# role.yaml
role: web
```

- `.yaml`, `.yml`, `.json` and `.jsonc` files are read. JSON may have comments and
  trailing commas. As in Puppet and Ansible, an unquoted YAML `yes` or `no` is a boolean.
- Other executable files are run and must print YAML or JSON. They run in parallel, on
  every collection, for at most 10 seconds. They must not change the system.
- A file that sets the name of a built-in section, such as `os`, is ignored with a warning.
- The file name does not matter. Later directories override earlier ones. If two files
  in one directory set the same fact, the last by name wins, with a warning.
- A file that fails is skipped with a warning. So is one that someone other than root or
  the current user could change. **On Windows permissions are not checked**, so restrict
  the directory yourself.
- Do not put secrets here: facts end up in reports.

## License

Apache-2.0
