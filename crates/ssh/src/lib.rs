//! MyXterm native SSH client engine (M06, ADR-0003), built on `russh`.
//!
//! ```text
//! connect(ConnectConfig, Arc<impl Broker>) -> Connection
//!   ├─ each hop (jumps nearest-first, then target): TCP (or direct-tcpip through the previous hop)
//!   │    → key exchange → host key checked against known_hosts → auth: agent → key files → password → kbd-interactive
//!   └─ Connection: open_shell(Pty) · exec(argv) · exec_output · open_sftp / open_sftp_stream · forward_local
//! ```
//!
//! Security policy (CLAUDE.md §5, VAULT_SESSION_EDITOR_R1):
//! - **Host keys:** `Known` connects; `Unknown` asks the broker (connect once; persisting is the separate
//!   [`KnownHosts::add`]); `Changed`, `@revoked` and `@cert-authority`-only hosts are always refused, before any credential
//!   is sent. Every jump hop is verified the same way.
//! - **Secrets** come only from [`Broker::prompt`], labelled with the hop. Each kind is asked at most once per hop unless
//!   the broker opts into a retry; a rejected password is never re-sent; Cancel aborts with nothing sent.
//! - **No `~/.ssh/config`** is read and nothing is written implicitly. Legacy algorithms (SHA-1 `ssh-rsa` host keys,
//!   SHA-1 KEX, CBC) are off.
//! - **Bounded**: per-channel message queues, keyboard-interactive rounds, banner and server-text sizes, agent identities,
//!   forwarded connections, file sizes.
//! - **Cleanup**: dropping a [`ForwardHandle`] stops its listener and connections; dropping a [`Connection`] stops its
//!   forwards and disconnects every hop.
//!
//! The crate is transport-only: no UI, no vault. The broker is the seam to both.

#![forbid(unsafe_code)]

mod broker;
mod channel;
mod client;
mod config;
mod connection;
mod error;
mod forward;
mod known_hosts;
mod paths;

pub use broker::{
    Answer, Broker, HopLabel, KbdPrompt, MAX_ATTEMPTS, Prompt, PromptKind, PromptKindTag, Secret,
    Unverified,
};
pub use channel::{
    ChannelEvent, ChannelReader, ChannelWriter, Exec, ExecOutput, Pty, Shell, shell_quote,
};
pub use client::{HopInfo, HostKeyStatus};
pub use config::{AgentSource, AuthMethods, ConnectConfig, HopConfig, Keepalive};
pub use connection::{Connection, SftpStream, connect};
pub use error::{Error, Result};
pub use forward::{ForwardHandle, LocalForward};
pub use known_hosts::{HostKey, HostKeyCheck, KnownHosts, SkippedLine, lookup_name};
pub use paths::{default_identity_files, default_known_hosts, default_ssh_dir};
pub use russh_sftp::client::SftpSession;
