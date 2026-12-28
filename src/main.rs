//! `pawabase`: start, connect, manage, and open the terminal UI.

use clap::Parser;
use pawabase_cli::{commands, output};
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = commands::Cli::parse();
    if let Err(error) = commands::run(cli) {
        output::fail(error);
    }
    ExitCode::SUCCESS
}
