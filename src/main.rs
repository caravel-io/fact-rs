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

use clap::Parser;
use std::io::{self, Write};
use std::process::ExitCode;

/// Print facts about this system as JSON. Anything that could not be read is a warning
/// on standard error.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Indent the output
    #[arg(short, long)]
    pretty: bool,
    /// Add the custom facts from this directory: YAML and JSON files, and programs that
    /// print either. Repeat it for more directories; later ones override earlier ones
    #[arg(short, long, value_name = "DIR")]
    custom: Vec<std::path::PathBuf>,
}

/// Unlike `eprintln!`, this cannot panic.
fn complain(message: std::fmt::Arguments) {
    let _ = writeln!(io::stderr(), "{message}");
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let collected = fact_rs::collect_with_custom(&cli.custom);
    for warning in &collected.warnings {
        complain(format_args!("warning: {warning}"));
    }
    let json = if cli.pretty {
        serde_json::to_string_pretty(&collected.facts)
    } else {
        serde_json::to_string(&collected.facts)
    };
    let written = json
        .map_err(io::Error::from)
        .and_then(|json| writeln!(io::stdout(), "{json}"));
    match written {
        // The reader has seen enough, as in `factrs | head`.
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => {
            complain(format_args!("error: {e}"));
            ExitCode::FAILURE
        }
        _ => ExitCode::SUCCESS,
    }
}
