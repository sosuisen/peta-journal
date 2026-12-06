//! HTTP and JSON between the conductor and the agents (ADR 114, decision 4). The agent serves
//! `POST /` with one `Request` as its body, and answers only the address of the conductor. The
//! conductor posts with a small client of its own.

use crate::agent::Agent;
use crate::wire::Request;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;

/// The largest body of a request that the agent reads.
const MAX_BODY: usize = 1024 * 1024;

pub fn listen(addr: SocketAddr) -> Result<tiny_http::Server, String> {
    tiny_http::Server::http(addr).map_err(|e| format!("cannot listen on {addr}: {e}"))
}

/// Answers requests until the program ends. A request from any address but the conductor's is
/// refused with 403; a request the agent refuses gets 400 and the reason.
pub fn serve(server: tiny_http::Server, agent: Agent, conductor: IpAddr) {
    for mut request in server.incoming_requests() {
        let from = request.remote_addr().map(|a| a.ip());
        let (status, body) = if from != Some(conductor) {
            (403, "only the conductor may ask".to_string())
        } else {
            let mut body = String::new();
            let read = request
                .as_reader()
                .take(MAX_BODY as u64)
                .read_to_string(&mut body);
            match read.map_err(|e| e.to_string()).and_then(|_| {
                let parsed: Request = serde_json::from_str(&body).map_err(|e| e.to_string())?;
                agent.handle(parsed)
            }) {
                Ok(answer) => (200, answer.to_string()),
                Err(why) => (400, why),
            }
        };
        let response = tiny_http::Response::from_string(body).with_status_code(status);
        let _ = request.respond(response);
    }
}

/// Posts a request to an agent and returns its answer. A status other than 200 is an error
/// that holds the status and the reason.
pub fn post(addr: SocketAddr, request: &Request, timeout: Duration) -> Result<Value, String> {
    let body = serde_json::to_string(request).map_err(|e| e.to_string())?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|e| e.to_string())?;
    let head = format!(
        "POST / HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .map_err(|e| e.to_string())?;
    stream
        .write_all(body.as_bytes())
        .map_err(|e| e.to_string())?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&answer);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or("an answer without a head")?;
    let status = head.split(' ').nth(1).unwrap_or_default();
    if status != "200" {
        return Err(format!("{status} {body}"));
    }
    serde_json::from_str(body).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{Agent, Limits};
    use crate::probe_root::PROBE_FOLDER;
    use crate::wire::{ClockReading, Request};
    use std::net::{IpAddr, Ipv4Addr};
    use std::time::Duration;
    use tempfile::TempDir;

    fn serve_one(conductor: IpAddr) -> (SocketAddr, TempDir, TempDir) {
        let dropbox = TempDir::new().unwrap();
        std::fs::create_dir(dropbox.path().join(PROBE_FOLDER)).unwrap();
        let log = TempDir::new().unwrap();
        let agent = Agent::start(dropbox.path(), log.path(), Limits::ADR).unwrap();
        let server = listen("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = server.server_addr().to_ip().unwrap();
        std::thread::spawn(move || serve(server, agent, conductor));
        (addr, dropbox, log)
    }

    const LOCAL: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

    // 指揮役のアドレスから来た命令に、agentがJSONで答える。
    #[test]
    fn the_agent_answers_the_conductor() {
        let (addr, _d, _l) = serve_one(LOCAL);
        let answer = post(addr, &Request::Clock, Duration::from_secs(5)).unwrap();
        let reading: ClockReading = serde_json::from_value(answer).unwrap();
        assert_eq!(reading.os, std::env::consts::OS);
    }

    // 指揮役でないアドレスから来た命令は、断る。
    #[test]
    fn the_agent_refuses_any_other_address() {
        let (addr, _d, _l) = serve_one(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2)));
        let error = post(addr, &Request::Clock, Duration::from_secs(5)).unwrap_err();
        assert!(error.contains("403"), "{error}");
    }

    // 断った命令は、理由とともにエラーになる。
    #[test]
    fn a_refused_command_is_an_error_with_its_reason() {
        let (addr, _d, _l) = serve_one(LOCAL);
        let request = Request::Delete {
            path: "run-1/f".into(),
            at: 0,
        };
        let error = post(addr, &request, Duration::from_secs(5)).unwrap_err();
        assert!(error.contains("400"), "{error}");
    }

    // 答えないアドレスへの命令は、エラーになる。
    #[test]
    fn a_post_to_nobody_is_an_error() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        assert!(post(addr, &Request::Clock, Duration::from_secs(2)).is_err());
    }
}
