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
    /// print either
    #[arg(short, long, value_name = "DIR")]
    custom: Option<std::path::PathBuf>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let collected = match &cli.custom {
        Some(dir) => fact_rs::collect_with_custom(dir),
        None => fact_rs::collect(),
    };
    for warning in &collected.warnings {
        eprintln!("warning: {warning}");
    }
    let json = if cli.pretty {
        serde_json::to_string_pretty(&collected.facts)
    } else {
        serde_json::to_string(&collected.facts)
    }
    .expect("facts are plain data");
    match writeln!(io::stdout(), "{json}") {
        // The reader has seen enough, as in `factrs | head`.
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
        _ => ExitCode::SUCCESS,
    }
}
