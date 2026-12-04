//! The sockets the server takes its connections on.

use std::future::Future;
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};

use futures::future::select_all;
use tokio::net::{TcpListener, TcpStream};

/// The machines the server takes connections from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// Any machine: a client on another PC can reach the server.
    Everywhere,
    /// This machine only. Windows asks the user to let a program through the firewall when it
    /// listens for other machines; it does not ask for this. A throw-away server has a new
    /// program path in each worktree, so it would ask again and again.
    ThisMachine,
}

/// The sockets of the server, listened to as one.
pub struct Listeners(Vec<TcpListener>);

impl Listeners {
    /// The addresses the server listens on.
    pub fn local_addrs(&self) -> io::Result<Vec<SocketAddr>> {
        self.0.iter().map(TcpListener::local_addr).collect()
    }
}

impl From<TcpListener> for Listeners {
    fn from(listener: TcpListener) -> Listeners {
        Listeners(vec![listener])
    }
}

/// Listens on the port of this machine over both IPv6 and IPv4. Port 0 takes a free port, the
/// same for both. The listening for every machine is in main.rs: no test can run it (see the
/// tests below).
///
/// On Windows, `localhost` is `::1` first. A client then waits about 2s for a refused IPv6
/// connect before it tries IPv4, each time it opens a new connection.
pub async fn this_machine(port: u16) -> io::Result<Listeners> {
    let (listeners, warning) = loopbacks(port, TcpListener::bind::<SocketAddr>).await?;
    if let Some(warning) = warning {
        tracing::warn!("{warning}");
    }
    Ok(listeners)
}

/// Listens on both loopbacks with `bind`, and gives a warning to log when it listens on IPv4
/// only. A test gives a `bind` that fails for IPv6, as on a machine without it.
async fn loopbacks<F>(
    port: u16,
    bind: impl Fn(SocketAddr) -> F,
) -> io::Result<(Listeners, Option<String>)>
where
    F: Future<Output = io::Result<TcpListener>>,
{
    // `::1` is not `127.0.0.1` mapped to IPv6, so one socket cannot take both
    let v4 = bind((Ipv4Addr::LOCALHOST, port).into()).await?;
    let port = v4.local_addr()?.port();
    match bind((Ipv6Addr::LOCALHOST, port).into()).await {
        Ok(v6) => Ok((Listeners(vec![v6, v4]), None)),
        // A machine with IPv6 turned off must still run the server
        Err(e) => Ok((
            Listeners(vec![v4]),
            Some(format!(
                "IPv6 is not available, listening on IPv4 only: {e}"
            )),
        )),
    }
}

impl axum::serve::Listener for Listeners {
    type Io = TcpStream;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (TcpStream, SocketAddr) {
        // The accept of axum retries after an error. Dropping the others is safe: a connection
        // stays in the queue of its socket until the next call
        let accepts = self
            .0
            .iter_mut()
            .map(|listener| Box::pin(axum::serve::Listener::accept(listener)));
        select_all(accepts).await.0
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.0[0].local_addr()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::serve::Listener;
    use std::net::IpAddr;

    /// Connects to the address and checks that the listeners take the connection.
    async fn taken(listeners: &mut Listeners, address: SocketAddr) -> bool {
        // A connection waits in the queue of its socket until it is accepted. One that is
        // refused, as to a loopback the machine does not have, is not waited for
        let Ok(_connection) = TcpStream::connect(address).await else {
            return false;
        };
        tokio::time::timeout(std::time::Duration::from_secs(5), listeners.accept())
            .await
            .is_ok()
    }

    /// Whether this machine has IPv6. A container in the cloud may have none: the server
    /// listens on IPv4 only there, and the tests check that.
    fn has_ipv6() -> bool {
        std::net::TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).is_ok()
    }

    /// The loopback addresses of this machine
    fn loopbacks_of_this_machine() -> Vec<IpAddr> {
        if has_ipv6() {
            vec![Ipv6Addr::LOCALHOST.into(), Ipv4Addr::LOCALHOST.into()]
        } else {
            vec![Ipv4Addr::LOCALHOST.into()]
        }
    }

    // この機械だけから受けるサーバーは、IPv6とIPv4のループバックのどちらからの接続も受ける。IPv6のない機械では、IPv4のループバックからだけ受ける。
    #[tokio::test]
    async fn a_server_for_this_machine_takes_connections_to_both_loopbacks() {
        let mut listeners = this_machine(0).await.unwrap();
        let port = listeners.local_addr().unwrap().port();

        let ipv6_taken = taken(&mut listeners, (Ipv6Addr::LOCALHOST, port).into()).await;
        assert_eq!(ipv6_taken, has_ipv6());
        assert!(taken(&mut listeners, (Ipv4Addr::LOCALHOST, port).into()).await);
    }

    // この機械だけから受けるサーバーは、ループバックのアドレスでだけ待ち受ける。IPv6のない機械では、IPv4のループバックだけである。
    #[tokio::test]
    async fn a_server_for_this_machine_listens_on_the_loopbacks_only() {
        let listeners = this_machine(0).await.unwrap();

        let addresses: Vec<IpAddr> = listeners
            .local_addrs()
            .unwrap()
            .iter()
            .map(SocketAddr::ip)
            .collect();
        assert_eq!(addresses, loopbacks_of_this_machine());
    }

    // IPv6のループバックで待ち受けられない機械では、サーバーはIPv4のループバックだけで待ち受け、その理由を警告として知らせる。
    #[tokio::test]
    async fn a_server_that_cannot_listen_on_the_ipv6_loopback_listens_on_ipv4_only_and_warns() {
        let without_ipv6 = |address: SocketAddr| async move {
            if address.is_ipv6() {
                return Err(io::Error::new(
                    io::ErrorKind::AddrNotAvailable,
                    "no IPv6 on this machine",
                ));
            }
            TcpListener::bind(address).await
        };

        let (mut listeners, warning) = loopbacks(0, without_ipv6).await.unwrap();

        let addresses = listeners.local_addrs().unwrap();
        let port = addresses[0].port();
        assert_ne!(port, 0);
        assert_eq!(addresses, [SocketAddr::from((Ipv4Addr::LOCALHOST, port))]);
        assert!(taken(&mut listeners, (Ipv4Addr::LOCALHOST, port).into()).await);
        assert_eq!(
            warning.as_deref(),
            Some("IPv6 is not available, listening on IPv4 only: no IPv6 on this machine")
        );
    }

    // No test listens for other machines (`Reach::Everywhere`): Windows would ask the developer
    // to let each new test program through the firewall, and the dialog takes the front from
    // the tests of the screen.
}
