//! The process `peta-journal.el` starts. It takes the address of the journal server, and then,
//! from a test, the shutdown limit in milliseconds.

use outliner_emacs::runtime::{run, Settings};
use std::process::ExitCode;

fn main() -> ExitCode {
    match Settings::from_args(std::env::args().skip(1)) {
        Ok(settings) => {
            run(settings);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("[outliner-emacs] {e}");
            ExitCode::from(2)
        }
    }
}
