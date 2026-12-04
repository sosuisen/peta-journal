//! `shell-check <s1|s2|common|waits> <shell or boundary> [--root <repository>] [--rules <folder>]`
//!
//! Prints what the check found. The exit code is 0 when it found nothing, 1 when it found
//! something, and 2 when it could not run.

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str =
    "usage: shell-check <s1|s2|common|waits> <shell or boundary> [--root <repository>] [--rules <folder>]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}

/// Runs the check that `args` name. True when it found nothing.
fn run(args: &[String]) -> Result<bool, String> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut root = manifest.join("../../..");
    let mut rules = manifest.join("rules");
    let (check, shell) = match args {
        [check, shell, ..] => (check.as_str(), shell.as_str()),
        _ => return Err(USAGE.to_string()),
    };
    let mut options = args[2..].iter();
    while let Some(option) = options.next() {
        let value = options.next().ok_or(USAGE)?;
        match option.as_str() {
            "--root" => root = PathBuf::from(value),
            "--rules" => rules = PathBuf::from(value),
            _ => return Err(USAGE.to_string()),
        }
    }
    let found: Vec<String> = match check {
        "s1" => {
            let report = shell_check::run_s1(&root, &rules, shell)?;
            let outside = report.outside.iter().map(|path| format!("outside: {path}"));
            let unused = report.unused.iter().map(|entry| format!("unused: {entry}"));
            outside.chain(unused).collect()
        }
        "s2" => {
            let report = shell_check::run_s2(&root, &rules, shell)?;
            let missing = report.missing.iter().map(|name| format!("missing: {name}"));
            let unknown = report
                .unknown_exclusions
                .iter()
                .map(|name| format!("unknown exclusion: {name}"));
            missing.chain(unknown).collect()
        }
        "common" => shell_check::run_common(&root, &rules, shell)?
            .iter()
            .map(ToString::to_string)
            .collect(),
        "waits" => shell_check::run_waits(&root, &rules, shell)?
            .iter()
            .map(ToString::to_string)
            .collect(),
        _ => return Err(USAGE.to_string()),
    };
    for line in &found {
        println!("{line}");
    }
    Ok(found.is_empty())
}
