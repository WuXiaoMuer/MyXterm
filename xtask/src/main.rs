//! MyXterm developer tasks: `cargo xtask <command>`.
//!
//! Cross-platform by design (no shell scripts), so Windows contributors run exactly the same commands.

#![forbid(unsafe_code)]

mod bundle;
mod fixtures;
mod status;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
Usage: cargo xtask <command>

Commands:
  status            Validate docs/features.toml + docs/bugs.toml and regenerate the numbers in docs/PROJECT_STATUS.md
  status --check    Validate and fail (exit 1) if PROJECT_STATUS.md is out of date (for CI)
  bundle-macos      Build target/release/MyXterm.app (release, unsigned)
  ssh-fixtures keys|up|down|status
                    Manage the test-only SSH servers in test-infrastructure/ssh (needs ssh-keygen + docker)
  help              Show this help
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["status"] => run(status::Mode::Write),
        ["status", "--check"] => run(status::Mode::Check),
        ["ssh-fixtures", action] => report(fixtures::run(&repo_root(), action)),
        ["bundle-macos"] => report(bundle::macos(&repo_root())),
        [] | ["help"] | ["--help"] | ["-h"] => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("error: unknown command: {}\n\n{USAGE}", other.join(" "));
            ExitCode::from(2)
        }
    }
}

fn run(mode: status::Mode) -> ExitCode {
    report(status::run(&repo_root(), mode))
}

fn report(outcome: Result<String, String>) -> ExitCode {
    match outcome {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The repository root is the parent of the `xtask` crate directory.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives inside the repository")
        .to_path_buf()
}
