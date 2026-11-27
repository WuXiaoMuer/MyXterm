//! Local port forwarding (`-L`): a loopback listener whose connections are carried over `direct-tcpip` channels.
//!
//! **Interim (SSH_ENGINE_R1 B1):** each forwarded connection is pumped like every channel, so a local client that stops
//! reading closes *its* forwarded connection once it falls `channel_byte_cap` behind, instead of stalling the transport.
//! Because a forward's inbound volume is chosen by the far end, that can also cut a legitimate bulk transfer to a slow
//! local reader. The tunnel manager must not be wired to this until consumer-driven windows land (ADR-0004).

use crate::channel::ChannelStream;
use crate::client::SshHandle;
use crate::error::{Error, Result};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::runtime::Handle as Runtime;
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};

/// What to forward.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalForward {
    /// Where to listen. Default `127.0.0.1:0` (an ephemeral loopback port). Loopback is shared by every local user on a
    /// multi-user machine.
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

/// A running forward. Dropping it stops the listener and every connection it carries (from any thread).
pub struct ForwardHandle {
    local_addr: SocketAddr,
    task: JoinHandle<()>,
}

impl ForwardHandle {
    /// The address actually bound (useful with port 0).
    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// True once the forward has stopped by itself (transport ended or the Connection was dropped).
    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }

    /// Stops the forward now (same as dropping it).
    pub fn stop(self) {}
}

impl Drop for ForwardHandle {
    fn drop(&mut self) {
        // Aborting the listener task drops its JoinSet, which aborts every per-connection task. `abort` needs no runtime
        // context.
        self.task.abort();
    }
}

pub(crate) struct Ctx {
    pub handle: Arc<SshHandle>,
    pub spec: LocalForward,
    pub stop: watch::Receiver<bool>,
    pub closed: watch::Receiver<Option<String>>,
    pub open_timeout: Duration,
    pub byte_cap: usize,
    pub rt: Runtime,
}

pub(crate) async fn start(ctx: Ctx) -> Result<ForwardHandle> {
    let spec = &ctx.spec;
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
    let rt = ctx.rt.clone();
    let task = rt.spawn(run(listener, ctx));
    Ok(ForwardHandle { local_addr, task })
}

async fn run(listener: TcpListener, ctx: Ctx) {
    let Ctx {
        handle,
        spec,
        mut stop,
        mut closed,
        open_timeout,
        byte_cap,
        rt,
    } = ctx;
    let mut conns = JoinSet::new();
    let max = spec.max_connections.max(1);
    loop {
        if *stop.borrow() || closed.borrow().is_some() {
            break;
        }
        tokio::select! {
            changed = stop.changed() => {
                if changed.is_err() {
                    break; // the Connection is gone
                }
            }
            // The transport ended by itself: stop listening now, not at the next accept (M8).
            _ = closed.changed() => {}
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
                    let rt = rt.clone();
                    conns.spawn(async move {
                        // A silent server must not pin a slot forever (F13).
                        let opened = tokio::time::timeout(
                            open_timeout,
                            h.channel_open_direct_tcpip(host, port, peer.ip().to_string(), u32::from(peer.port())),
                        )
                        .await;
                        let Ok(Ok(ch)) = opened else {
                            return; // dropping `sock` tells the local client it failed
                        };
                        let mut remote = ChannelStream::new(ch, byte_cap, &rt);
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
