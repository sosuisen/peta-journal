//! The command line of sync-probe (ADR 114, decision 1):
//!
//! ```text
//! sync-probe agent --dropbox <folder> --listen <ip> --conductor <ip> --log <folder> [--port <n>]
//! sync-probe run <scene|all> --agents <name>=<ip>,... --out <folder> [--resume] [--port <n>]
//! ```
//!
//! `<scene>` may name several scenes, separated by commas (`S2,S3`).

use crate::wire::DEFAULT_PORT;
use std::net::{IpAddr, SocketAddr};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentArgs {
    pub dropbox: PathBuf,
    pub listen: IpAddr,
    pub conductor: IpAddr,
    pub log: PathBuf,
    pub port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunArgs {
    /// The scene ids, or `all`.
    pub scenes: Vec<String>,
    /// Each device and the address of its agent, spica's too.
    pub agents: Vec<(String, SocketAddr)>,
    pub out: PathBuf,
    pub resume: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Agent(AgentArgs),
    Run(RunArgs),
}

pub const USAGE: &str = "usage:
  sync-probe agent --dropbox <folder> --listen <ip> --conductor <ip> --log <folder> [--port <n>]
  sync-probe run <scene|all> --agents <name>=<ip>,... --out <folder> [--resume] [--port <n>]";

/// The command of the arguments after the name of the program.
pub fn parse(args: &[String]) -> Result<Command, String> {
    let (command, rest) = args.split_first().ok_or(USAGE)?;
    let mut values: Vec<(String, Option<String>)> = Vec::new();
    let mut positional = Vec::new();
    let mut it = rest.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--resume" => values.push((arg.clone(), None)),
            flag if flag.starts_with("--") => {
                let value = it.next().ok_or(format!("{flag} needs a value"))?;
                values.push((flag.to_string(), Some(value.clone())));
            }
            _ => positional.push(arg.clone()),
        }
    }
    let take = |name: &str| -> Result<String, String> {
        values
            .iter()
            .find(|(n, _)| n == name)
            .and_then(|(_, v)| v.clone())
            .ok_or(format!("{name} is missing\n{USAGE}"))
    };
    let port = match values.iter().find(|(n, _)| n == "--port") {
        Some((_, Some(p))) => p.parse::<u16>().map_err(|_| format!("not a port: {p}"))?,
        _ => DEFAULT_PORT,
    };
    let known: &[&str] = match command.as_str() {
        "agent" => &["--dropbox", "--listen", "--conductor", "--log", "--port"],
        "run" => &["--agents", "--out", "--resume", "--port"],
        _ => return Err(USAGE.to_string()),
    };
    if let Some((unknown, _)) = values.iter().find(|(n, _)| !known.contains(&n.as_str())) {
        return Err(format!("unknown argument {unknown}\n{USAGE}"));
    }
    let ip = |name: &str| -> Result<IpAddr, String> {
        let text = take(name)?;
        text.parse()
            .map_err(|_| format!("{name}: not an IP address: {text}"))
    };
    match command.as_str() {
        "agent" => {
            if !positional.is_empty() {
                return Err(USAGE.to_string());
            }
            Ok(Command::Agent(AgentArgs {
                dropbox: PathBuf::from(take("--dropbox")?),
                listen: ip("--listen")?,
                conductor: ip("--conductor")?,
                log: PathBuf::from(take("--log")?),
                port,
            }))
        }
        _ => {
            let [scenes] = positional.as_slice() else {
                return Err(USAGE.to_string());
            };
            Ok(Command::Run(RunArgs {
                scenes: scenes.split(',').map(str::to_string).collect(),
                agents: agents(&take("--agents")?, port)?,
                out: PathBuf::from(take("--out")?),
                resume: values.iter().any(|(n, _)| n == "--resume"),
            }))
        }
    }
}

/// `name=ip[:port],...`; an address without a port takes `port`.
fn agents(text: &str, port: u16) -> Result<Vec<(String, SocketAddr)>, String> {
    text.split(',')
        .map(|item| {
            let (name, address) = item
                .split_once('=')
                .ok_or(format!("--agents: not <name>=<ip>: {item}"))?;
            let address = address
                .parse::<SocketAddr>()
                .or_else(|_| {
                    address
                        .parse::<IpAddr>()
                        .map(|ip| SocketAddr::new(ip, port))
                })
                .map_err(|_| format!("--agents: not an IP address: {address}"))?;
            Ok((name.to_string(), address))
        })
        .collect()
}

/// Refuses a folder for the records or the results whose path names a Dropbox folder anywhere
/// (decision 1). The conductor does not know where the Dropbox folder is, so it goes by the name;
/// the agent also checks that `--log` is not inside `--dropbox`.
pub fn refuse_dropbox_name(path: &Path) -> Result<(), String> {
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    let named = path.components().any(|c| match c {
        Component::Normal(name) => name.to_string_lossy().to_lowercase().starts_with("dropbox"),
        _ => false,
    });
    if named {
        return Err(format!(
            "refused: {} names a Dropbox folder",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};
    use std::path::PathBuf;

    fn args(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_string).collect()
    }

    // agentの起動引数を読む。ポートは、渡さなければ47114である。
    #[test]
    fn reads_the_arguments_of_the_agent() {
        let parsed = parse(&args(
            "agent --dropbox /box --listen 192.168.1.2 --conductor 192.168.1.1 --log /var/probe",
        ))
        .unwrap();
        assert_eq!(
            parsed,
            Command::Agent(AgentArgs {
                dropbox: PathBuf::from("/box"),
                listen: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 2)),
                conductor: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1)),
                log: PathBuf::from("/var/probe"),
                port: 47114,
            })
        );
    }

    // runの起動引数を読み、端末ごとのアドレスに、ポートを付ける。
    #[test]
    fn reads_the_arguments_of_the_conductor() {
        let parsed = parse(&args("run S2,S3 --agents spica=10.0.0.1,polaris=10.0.0.2:5000,achernar=10.0.0.3 --out /repo/docs/sync-probe --resume --port 6000")).unwrap();
        let Command::Run(run) = parsed else { panic!() };
        assert_eq!(run.scenes, vec!["S2".to_string(), "S3".to_string()]);
        assert_eq!(
            run.agents[0],
            ("spica".to_string(), "10.0.0.1:6000".parse().unwrap())
        );
        assert_eq!(
            run.agents[1],
            ("polaris".to_string(), "10.0.0.2:5000".parse().unwrap())
        );
        assert_eq!(run.out, PathBuf::from("/repo/docs/sync-probe"));
        assert!(run.resume);
    }

    // allは、すべての場面である。
    #[test]
    fn all_is_every_scene() {
        let Command::Run(run) = parse(&args(
            "run all --agents a=10.0.0.1,b=10.0.0.2,c=10.0.0.3 --out /o",
        ))
        .unwrap() else {
            panic!()
        };
        assert_eq!(run.scenes, vec!["all".to_string()]);
        assert!(!run.resume);
    }

    // 足りない引数、知らない引数、誤ったアドレスは、断る。
    #[test]
    fn refuses_missing_unknown_or_wrong_arguments() {
        for line in [
            "agent --dropbox /box --listen 10.0.0.2 --conductor 10.0.0.1",
            "agent --dropbox /box --listen nowhere --conductor 10.0.0.1 --log /l",
            "agent --dropbox /box --listen 10.0.0.2 --conductor 10.0.0.1 --log /l --verbose",
            "run all --out /o",
            "run all --agents spica --out /o",
            "run --agents a=10.0.0.1 --out /o",
            "probe",
            "",
        ] {
            assert!(parse(&args(line)).is_err(), "{line}");
        }
    }

    // 記録と結果のフォルダーの名前のどこかがDropboxなら、断る。
    #[test]
    fn refuses_a_folder_with_dropbox_in_its_path() {
        assert!(refuse_dropbox_name(&PathBuf::from("/home/me/Dropbox/logs")).is_err());
        assert!(
            refuse_dropbox_name(&PathBuf::from(
                "/Users/me/Library/CloudStorage/Dropbox-Personal/x"
            ))
            .is_err()
        );
        assert!(refuse_dropbox_name(&PathBuf::from("/home/me/dropbox (old)")).is_err());
        assert!(
            refuse_dropbox_name(&PathBuf::from("/home/me/src/peta-journal/docs/sync-probe"))
                .is_ok()
        );
    }
}
