//! The entry point of sync-probe. The developer starts it on the three devices (ADR 114,
//! decision 8); the AI never does.

use std::io::BufRead;
use std::net::SocketAddr;
use std::process::ExitCode;
use sync_probe::agent::{Agent, Limits};
use sync_probe::cli::{self, Command};
use sync_probe::conductor::{self, Operator, Timing};
use sync_probe::http;

/// The developer at the terminal of the conductor.
struct Terminal;

impl Operator for Terminal {
    fn say(&mut self, message: &str) {
        println!("{message}");
    }

    fn confirm(&mut self, message: &str) {
        println!("{message}");
        let _ = std::io::stdin().lock().read_line(&mut String::new());
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    match cli::parse(args)? {
        Command::Agent(a) => {
            cli::refuse_dropbox_name(&a.log)?;
            let agent = Agent::start(&a.dropbox, &a.log, Limits::ADR)?;
            let server = http::listen(SocketAddr::new(a.listen, a.port))?;
            println!(
                "sync-probe agent: listening on {}:{}, for {} only",
                a.listen, a.port, a.conductor
            );
            http::serve(server, agent, a.conductor);
            Ok(())
        }
        Command::Run(r) => conductor::run(&r, Timing::ADR, &mut Terminal),
    }
}
