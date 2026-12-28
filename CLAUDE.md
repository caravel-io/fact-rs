# fact-rs

A Rust library and the `factrs` command. They gather mostly static facts about a system,
in the same shape on Linux, macOS and Windows. The README describes the facts and custom
facts for users.

## Layout

- `src/facts.rs`: the payload types. This is the public schema.
- `src/lib.rs`: `collect()` and `collect_with_custom()`; reads the sections in parallel.
- `src/<section>.rs`: one collector per section (`os`, `cpu`, `network` and so on).
- `src/custom.rs`: custom facts from YAML and JSON files and programs.
- `src/main.rs`: the `factrs` command (`cli` feature, on by default).
- `sample/`: anonymized sample data, not part of the published crate.

## Commands

```sh
cargo run -- --pretty
cargo test
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo clippy --lib --no-default-features -- -D warnings
```

Most collectors have code for each platform. Lint the others from any machine after
`rustup target add <target>`:

```sh
cargo clippy --target aarch64-apple-darwin --all-features -- -D warnings
cargo clippy --target x86_64-pc-windows-msvc --all-features -- -D warnings
```

`tests/distros.sh <static factrs binary>` checks stock distribution images. It needs Docker
and jq. CI runs it, and runs the tests on Linux, macOS and Windows.

## Design rules

- Keep it simple and easy to maintain.
- No `unsafe` code, and no `unwrap`, `expect` or panics outside tests. Lints enforce this.
- Collect facts worth automating or taking inventory against, not everything. Leave out
  values that change all the time, such as free memory, used space and load.
- Use the same keys on every platform. Sizes are in bytes.
- What every system has must not be an `Option`: users then need not handle null. Give it a
  sensible value where a system has none (`localhost`, `rolling`), or omit its section if it
  cannot be read. Keep `Option` for what can really be absent.
- Collecting never fails. Omit a section that cannot be read, with a warning. A warning
  means that something is really wrong (owner, 2026-12-26). What does not apply to a system, is
  not supported on it, or needs root, is `null` or empty without one.
- Built-in facts read the system natively. Do not run external programs or make network
  requests. Only custom facts run programs.
- Do not add a crate for a single piece of information, or anything that needs an uncommon
  system library.
- Never collect secrets, SSH keys or details of the user running it. Mount options and
  devices have user names and passwords removed.
- Never commit real host data, including in tests and `sample/`.

## Changing facts

- Every field in `src/facts.rs` needs a doc comment: the `schema` feature publishes them.
- Update the table in `README.md` and add an entry to `CHANGELOG.md`.
- A new section also needs its name in `RESERVED` in `src/custom.rs`, so custom facts
  cannot replace it.
- Renaming or removing a key is a breaking change.

## Known gaps

- `disks` and `cpu.sockets` are not collected on macOS and Windows.
- Windows does not check who can change custom fact files.
- macOS builds link Apple frameworks, so build them on a Mac.
