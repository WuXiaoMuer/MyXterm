//! Session channels: interactive shell with a PTY, exec with structured argv, and the SFTP subsystem.
//!
//! Buffers are bounded: each channel has a fixed-size message queue (`ConnectConfig::channel_buffer`); when it is full the
//! transport stops reading (backpressure) instead of growing memory. Writes wait for the peer's SSH window.

use crate::error::{Error, Result};
use bytes::Bytes;
use russh::client::Msg;
use russh::{Channel, ChannelMsg, ChannelReadHalf, ChannelWriteHalf};
use std::collections::VecDeque;
use std::time::Duration;

/// Something that arrived on a channel. `recv` returning `None` means the channel is closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelEvent {
    /// Stdout (for a PTY shell: everything the terminal shows).
    Data(Bytes),
    /// Stderr (extended data type 1).
    Stderr(Bytes),
    ExitStatus(u32),
    ExitSignal {
        signal: String,
        core_dumped: bool,
    },
    /// The remote will send no more data.
    Eof,
}

/// PTY parameters for [`crate::Connection::open_shell`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pty {
    pub term: String,
    pub cols: u32,
    pub rows: u32,
}

impl Pty {
    pub fn new(term: impl Into<String>, cols: u32, rows: u32) -> Pty {
        Pty {
            term: term.into(),
            cols,
            rows,
        }
    }
}

/// The receiving side of a channel.
pub struct ChannelReader {
    rx: ChannelReadHalf,
    pending: VecDeque<ChannelEvent>,
    closed: bool,
}

impl ChannelReader {
    /// Next event, or `None` once the channel is closed.
    pub async fn recv(&mut self) -> Option<ChannelEvent> {
        if let Some(ev) = self.pending.pop_front() {
            return Some(ev);
        }
        while !self.closed {
            match self.rx.wait().await {
                None | Some(ChannelMsg::Close) => self.closed = true,
                Some(msg) => {
                    if let Some(ev) = to_event(msg) {
                        return Some(ev);
                    }
                }
            }
        }
        None
    }
}

fn to_event(msg: ChannelMsg) -> Option<ChannelEvent> {
    match msg {
        ChannelMsg::Data { data } => Some(ChannelEvent::Data(data)),
        ChannelMsg::ExtendedData { data, ext: 1 } => Some(ChannelEvent::Stderr(data)),
        ChannelMsg::Eof => Some(ChannelEvent::Eof),
        ChannelMsg::ExitStatus { exit_status } => Some(ChannelEvent::ExitStatus(exit_status)),
        ChannelMsg::ExitSignal {
            signal_name,
            core_dumped,
            ..
        } => Some(ChannelEvent::ExitSignal {
            signal: format!("{signal_name:?}"),
            core_dumped,
        }),
        _ => None,
    }
}

/// The sending side of a channel. Dropping it closes the channel.
pub struct ChannelWriter {
    tx: Option<ChannelWriteHalf<Msg>>,
}

impl ChannelWriter {
    fn tx(&self) -> Result<&ChannelWriteHalf<Msg>> {
        self.tx.as_ref().ok_or(Error::Closed)
    }

    /// Sends bytes, waiting for the peer's window (backpressure).
    pub async fn write(&self, data: &[u8]) -> Result<()> {
        self.tx()?
            .data(data)
            .await
            .map_err(|e| Error::Channel(e.to_string()))
    }

    /// Tells the server the terminal size changed (meaningful only with a PTY).
    pub async fn resize(&self, cols: u32, rows: u32) -> Result<()> {
        self.tx()?
            .window_change(cols, rows, 0, 0)
            .await
            .map_err(|e| Error::Channel(e.to_string()))
    }

    /// Half-closes: no more input from us.
    pub async fn eof(&self) -> Result<()> {
        self.tx()?
            .eof()
            .await
            .map_err(|e| Error::Channel(e.to_string()))
    }

    pub async fn close(mut self) -> Result<()> {
        if let Some(tx) = self.tx.take() {
            tx.close()
                .await
                .map_err(|e| Error::Channel(e.to_string()))?;
        }
        Ok(())
    }
}

impl Drop for ChannelWriter {
    fn drop(&mut self) {
        if let Some(tx) = self.tx.take()
            && let Ok(rt) = tokio::runtime::Handle::try_current()
        {
            rt.spawn(async move {
                let _ = tx.close().await;
            });
        }
    }
}

/// An interactive shell on a PTY.
pub struct Shell {
    pub reader: ChannelReader,
    pub writer: ChannelWriter,
}

impl Shell {
    pub async fn recv(&mut self) -> Option<ChannelEvent> {
        self.reader.recv().await
    }
    pub async fn write(&self, data: &[u8]) -> Result<()> {
        self.writer.write(data).await
    }
    pub async fn resize(&self, cols: u32, rows: u32) -> Result<()> {
        self.writer.resize(cols, rows).await
    }
    /// Separate halves so reading and writing can live in different tasks.
    pub fn split(self) -> (ChannelReader, ChannelWriter) {
        (self.reader, self.writer)
    }
}

/// A running remote command.
pub struct Exec {
    pub reader: ChannelReader,
    pub writer: ChannelWriter,
}

impl Exec {
    pub async fn recv(&mut self) -> Option<ChannelEvent> {
        self.reader.recv().await
    }
}

/// Collected output of [`crate::Connection::exec_output`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit_status: Option<u32>,
    /// Output exceeded the limit; the channel was closed early.
    pub truncated: bool,
}

/// Quotes argv for the remote POSIX shell. SSH `exec` carries one command string that the server hands to the user's
/// shell, so structured arguments are turned into a string where every argument is literal: words made only of
/// `[A-Za-z0-9_@%+=:,./-]` pass as-is, everything else is single-quoted (`'` becomes `'\''`). NUL is rejected.
/// Non-POSIX remote shells (Windows `cmd.exe`, network-device CLIs) do not follow these rules.
pub fn shell_quote<S: AsRef<str>>(argv: &[S]) -> Result<String> {
    if argv.is_empty() {
        return Err(Error::Config("empty argv".into()));
    }
    let mut out = String::new();
    for (i, arg) in argv.iter().enumerate() {
        let arg = arg.as_ref();
        if arg.contains('\0') {
            return Err(Error::Config("argument contains NUL".into()));
        }
        if i > 0 {
            out.push(' ');
        }
        let safe = !arg.is_empty()
            && arg
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&b));
        if safe {
            out.push_str(arg);
        } else {
            out.push('\'');
            out.push_str(&arg.replace('\'', r"'\''"));
            out.push('\'');
        }
    }
    Ok(out)
}

/// Waits for the reply to a `want_reply` channel request. Events that arrive first are kept for the reader.
pub(crate) async fn wait_reply(
    ch: &mut Channel<Msg>,
    pending: &mut VecDeque<ChannelEvent>,
    what: &'static str,
    timeout: Duration,
) -> Result<()> {
    let fut = async {
        loop {
            match ch.wait().await {
                Some(ChannelMsg::Success) => return Ok(()),
                Some(ChannelMsg::Failure) => return Err(Error::RequestRefused(what)),
                None | Some(ChannelMsg::Close) => {
                    return Err(Error::Channel(format!("closed before the {what} reply")));
                }
                Some(other) => {
                    if let Some(ev) = to_event(other) {
                        if pending.len() >= 1024 {
                            return Err(Error::Channel("too much data before the reply".into()));
                        }
                        pending.push_back(ev);
                    }
                }
            }
        }
    };
    tokio::time::timeout(timeout, fut)
        .await
        .map_err(|_| Error::Channel(format!("no reply to the {what} request within {timeout:?}")))?
}

pub(crate) fn halves(
    ch: Channel<Msg>,
    pending: VecDeque<ChannelEvent>,
) -> (ChannelReader, ChannelWriter) {
    let (rx, tx) = ch.split();
    (
        ChannelReader {
            rx,
            pending,
            closed: false,
        },
        ChannelWriter { tx: Some(tx) },
    )
}

pub(crate) async fn collect(mut exec: Exec, max_bytes: usize) -> ExecOutput {
    let mut out = ExecOutput {
        stdout: Vec::new(),
        stderr: Vec::new(),
        exit_status: None,
        truncated: false,
    };
    while let Some(ev) = exec.recv().await {
        match ev {
            ChannelEvent::Data(d) | ChannelEvent::Stderr(d)
                if out.stdout.len() + out.stderr.len() + d.len() > max_bytes =>
            {
                out.truncated = true;
                let _ = exec.writer.close().await;
                return out;
            }
            ChannelEvent::Data(d) => out.stdout.extend_from_slice(&d),
            ChannelEvent::Stderr(d) => out.stderr.extend_from_slice(&d),
            ChannelEvent::ExitStatus(s) => out.exit_status = Some(s),
            ChannelEvent::ExitSignal { .. } | ChannelEvent::Eof => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting() {
        assert_eq!(shell_quote(&["uname", "-a"]).unwrap(), "uname -a");
        assert_eq!(
            shell_quote(&["echo", "a b", "it's", "$(rm -rf /)", "`x`", ""]).unwrap(),
            r"echo 'a b' 'it'\''s' '$(rm -rf /)' '`x`' ''"
        );
        assert_eq!(
            shell_quote(&["ls", "/tmp/x.y,z@h:1"]).unwrap(),
            "ls /tmp/x.y,z@h:1"
        );
        assert!(shell_quote::<&str>(&[]).is_err());
        assert!(shell_quote(&["a\0b"]).is_err());
        assert_eq!(shell_quote(&["a\nb"]).unwrap(), "'a\nb'");
    }
}
