//! Local port forwarding (`-L`): a loopback listener whose connections are carried over `direct-tcpip` channels.

use crate::client::SshHandle;
use crate::error::{Error, Result};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};

/// What to forward.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalForward {
    /// Where to listen. Default `127.0.0.1:0` (an ephemeral loopback port).
    pub bind: SocketAddr,
    /// Destination as seen from the SSH server.
    pub remote_host: String,
    pub remote_port: u16,
    /// Listening on a non-loopback address exposes the tunnel to the network; it needs this explicit opt-in.
    pub allow_non_loopback: bool,
    /// Concurrent forwarded connections; further ones are refused (closed) until one ends.
    pub max_connections: usize,
}

impl LocalForward {
    pub fn new(remote_host: impl Into<String>, remote_port: u16) -> LocalForward {
        LocalForward {
            bind: SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            remote_host: remote_host.into(),
            remote_port,
            allow_non_loopback: false,
            max_connections: 64,
        }
    }
}

/// A running forward. Dropping it stops the listener and every connection it carries.
pub struct ForwardHandle {
    local_addr: SocketAddr,
    task: JoinHandle<()>,
}

impl ForwardHandle {
    /// The address actually bound (useful with port 0).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Stops the forward now (same as dropping it).
    pub fn stop(self) {}
}

impl Drop for ForwardHandle {
    fn drop(&mut self) {
        // Aborting the listener task drops its JoinSet, which aborts every per-connection task.
        self.task.abort();
    }
}

pub(crate) async fn start(
    handle: Arc<SshHandle>,
    spec: LocalForward,
    closed: watch::Receiver<bool>,
) -> Result<ForwardHandle> {
    if !spec.bind.ip().is_loopback() && !spec.allow_non_loopback {
        return Err(Error::Forward(format!(
            "refusing to listen on non-loopback {}; set allow_non_loopback to expose the tunnel",
            spec.bind
        )));
    }
    if spec.remote_host.is_empty() || spec.remote_host.chars().any(|c| c.is_control()) {
        return Err(Error::Forward("invalid remote host".into()));
    }
    let listener = TcpListener::bind(spec.bind)
        .await
        .map_err(|e| Error::Forward(format!("bind {}: {e}", spec.bind)))?;
    let local_addr = listener
        .local_addr()
        .map_err(|e| Error::Forward(e.to_string()))?;
    let task = tokio::spawn(run(listener, handle, spec, closed));
    Ok(ForwardHandle { local_addr, task })
}

async fn run(
    listener: TcpListener,
    handle: Arc<SshHandle>,
    spec: LocalForward,
    mut closed: watch::Receiver<bool>,
) {
    let mut conns = JoinSet::new();
    let max = spec.max_connections.max(1);
    loop {
        if *closed.borrow() || handle.is_closed() {
            break;
        }
        tokio::select! {
            changed = closed.changed() => {
                if changed.is_err() {
                    break; // the Connection is gone
                }
            }
            Some(_) = conns.join_next(), if !conns.is_empty() => {}
            accepted = listener.accept() => match accepted {
                Ok((sock, peer)) => {
                    if conns.len() >= max {
                        drop(sock);
                        continue;
                    }
                    let _ = sock.set_nodelay(true);
                    let h = handle.clone();
                    let host = spec.remote_host.clone();
                    let port = u32::from(spec.remote_port);
                    conns.spawn(async move {
                        let ch = match h
                            .channel_open_direct_tcpip(host, port, peer.ip().to_string(), u32::from(peer.port()))
                            .await
                        {
                            Ok(ch) => ch,
                            Err(_) => return, // dropping `sock` tells the local client it failed
                        };
                        let mut remote = ch.into_stream();
                        let mut sock = sock;
                        let _ = tokio::io::copy_bidirectional(&mut sock, &mut remote).await;
                    });
                }
                // EMFILE and friends: back off briefly instead of spinning.
                Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            },
        }
    }
    conns.shutdown().await;
}
