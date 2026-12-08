//! `superfastcsv-cli`: the headless commands as a console program.
//!
//! The app itself is a GUI program on Windows, so cmd and PowerShell don't
//! wait for it or see its exit code. This one is a normal console program:
//! the shell waits, output goes to stdout (pipes and `>` work), and
//! `%ERRORLEVEL%` / `$LASTEXITCODE` hold the result. It contains no window
//! code, so it starts instantly. The commands are the same as
//! `superfastcsv <command>` (src/cli.rs).

// The shared modules also hold helpers only the app uses.
#![allow(dead_code, unused_imports)]

#[path = "../cli/mod.rs"]
mod cli;
#[path = "../csv/mod.rs"]
mod csv;
#[path = "../fsio.rs"]
mod fsio;
#[path = "../ops.rs"]
mod ops;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("--version" | "-V" | "version") => {
            println!("superfastcsv-cli {}", env!("CARGO_PKG_VERSION"));
            0
        }
        _ => cli::run(&args),
    };
    std::process::exit(code);
}
