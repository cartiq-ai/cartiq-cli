use clap::Parser;
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = cartiq_cli::cli::Cli::parse();
    ExitCode::from(cartiq_cli::run(cli))
}
