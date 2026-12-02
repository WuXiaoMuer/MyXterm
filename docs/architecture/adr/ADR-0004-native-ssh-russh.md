# ADR-0004: Native SSH engine on `russh` (`crates/ssh`), system OpenSSH kept as fallback

Status: **Accepted** (2026-11-27, M06 start) · evidence: `docs/architecture/SSH_STACK_EVAL.md` (T2.4 spike), `crates/ssh` tests ·
Design review R1: SSH_ENGINE_R1; our response and what changed are in the CHANGELOG (SSH engine, design review R1 fixes).

## Context
v0.1–v0.3 run the system `/usr/bin/ssh` as a ControlMaster (`apps/desktop/src/connect.rs`) and put SFTP on that master
(`crates/files`). That cannot do what M06 needs:
- **Auth broker** (SSH-013, VAULT_SESSION_EDITOR_R1): with a child `ssh` we cannot see which hop a prompt is for, cannot
  limit how often a secret is sent, and prompt text is the only signal (B2: not a security boundary).
- **Host keys** (SSH-008): with a child `ssh` we never see the presented key, so per-host pinning and an honest first-use
  card are impossible.
- **Windows**: there is no ControlMaster on Windows OpenSSH, so "one sign-in for terminal + Files + tunnels" does not exist
  there without our own transport.
- **Forwards** (TUN-001) want typed handles and lifecycle, not `-L` arguments on a child.

## Decision
1. New crate `crates/ssh` (`myxterm-ssh`) on **russh 0.65.4** (+ russh-sftp 4.0.0, already in the workspace), default
   features: `aws-lc-rs` crypto, RSA, zlib (compiled in, but compression is not advertised). Apache-2.0; `cargo deny`
   licenses/advisories/bans/sources are clean for it on all six release targets (a dependency check, not a build: the
   Windows and ARM64 builds of `aws-lc-sys` are verified only by CI). No crypto of our own: hashed known_hosts use RustCrypto `hmac`/`sha1` (the versions russh
   already pulls in), fingerprints come from `ssh-key`.
2. **Why russh** (spike numbers in SSH_STACK_EVAL): pure Rust, every auth path the fixtures cover works (password,
   ed25519, keyboard-interactive TOTP, user certificates, jump via `direct-tcpip`), legacy algorithms are off by default with
   per-host opt-in possible, flow control keeps RSS flat under a 256 MiB flood, LAN SFTP is 1.9× OpenSSH. Alternatives:
   libssh2 (C + OpenSSL, slow-moving, no clear wins), libssh (LGPL static linking; banned in `deny.toml`), only the system
   ssh (see Context). Risks: one lead maintainer, frequent breaking releases, 2026 advisories. Mitigation: russh types stay
   inside the crate (public API is ours: `HostKey`, `Prompt`, `ChannelEvent`, `ChannelStream`, `Error` (russh errors as
   text); the one exception is the re-exported `russh_sftp::client::SftpSession`, until our own SFTP engine lands), `cargo deny` is a CI gate, and the system-ssh path stays.
3. **Policy in the engine, not in callers**: known_hosts is checked for every hop before any credential is sent; Changed,
   `@revoked`, `@cert-authority`-only hosts and hosts pinned by an entry we can't read (`Unverifiable`) are refused;
   Unknown goes to the broker and is never persisted implicitly. `KnownHosts::add` is a separate call that appends one
   line like OpenSSH (follows symlinks, file lock + in-process mutex) and refuses unless the host is currently Unknown. Each prompt kind is asked at most once per hop unless the broker opts in
   (hard cap 3); wrong passwords are never re-sent; Cancel aborts with nothing sent. SHA-1 `ssh-rsa` host keys are not
   offered. Host-key algorithms already recorded for a host are preferred, so a genuine server presents a key we can
   compare, and any recorded key that differs, of any type, is a Changed hard stop.
4. **No `~/.ssh/config` in the native engine.** Callers resolve sessions (our store, or the v0.2 import) into an explicit
   `ConnectConfig`. Reading OpenSSH config semantics into the native path would make "where do the bytes go" depend on a
   file we do not control (VAULT_SESSION_EDITOR_R1 B2.4).

5. **Flow control (R1 B1).** russh re-opens a channel's window when data *arrives* and then waits on a bounded
   per-channel queue, so one unread channel used to freeze the whole transport (other channels, keepalives, disconnect,
   every hop behind a jump). Interim design, in the engine: every channel (shell, exec, SFTP, forwarded connection, jump
   hop) has a pump task that always drains russh's queue into an engine queue capped in **bytes**
   (`ConnectConfig::channel_byte_cap`, default 16 MiB). A consumer that falls further behind gets **its channel** closed
   with `ChannelCloseReason::Overflow`; the transport and the other channels keep running. Accepted for terminal + SFTP
   (SFTP inbound is bounded by our outstanding requests). **Forwards must not be wired into the tunnel manager on the
   interim**: their inbound volume is chosen by the far end, so a legitimate bulk transfer to a slow local reader can be
   cut. The real fix is consumer-driven window adjustment in russh (send `WINDOW_ADJUST` when the consumer takes data);
   to be proposed upstream and carried as a pinned patch if needed, before TUN-001 uses the engine.
   **Status 2026-12-02 (F-COR-1): direction approved by the design review, not ready to code, not implemented.**
   The interim also carries X11 forwarding (4 MiB cap), and the shell cap is reachable by an honest fast server with
   a slow consumer. Planned fix: (a) russh carried as a vendored, verifiable patch now (pristine crates.io import + one
   `.patch`, a CI check that the tarball plus the patch equals the vendored copy, licence text, per-file change
   notices, THIRD_PARTY_LICENSES and About updated), proposed upstream; a public fork is the owner's decision and
   not a precondition. A per-connection `Config` flag makes every channel's window consumer-driven (no automatic
   `WINDOW_ADJUST` on receipt); a synchronous `window_consumed(bytes)` returns credit, clamped to the window (a
   truncation is logged), and is a no-op for an unknown or closed channel. (b) The engine returns credit when the
   consumer takes data, batched at a quarter window with no timer, never awaited by the pump, also for data it drops
   or that is still queued when a reader is dropped; no credit after a violation. (c) The pump coalesces small data
   events so the byte cap bounds memory, not packet count; `channel_byte_cap >= 2 x window` is validated; a peer that
   sends more than the window it was given is detected in payload bytes and closed with its own reason, separate from
   the memory cap and the X11 pre-authentication limit. Entry conditions before coding (FLOW_CONTROL_R1 M4-M7): the
   verifiable vendoring above; confirm whether cargo-deny/cargo-audit match RustSec advisories for a path crate
   (believed not, unverified; a git fork would have the same gap) and add a compensating check plus an exit plan;
   before/after benchmarks (shell and SFTP throughput, echo during a flood, RSS during a paused flood). Release-gate
   tests (FLOW_CONTROL_R1 Q6): a wire-level proof that the server never sends more than granted; a 128 MiB flood with
   the consumer paused 5 s keeps the channel, stays within one window and arrives byte-exact (hash); every channel kind
   moves more than three windows; an X11 channel to a stalled X server stalls the X client instead of closing; a
   forward with a stalled local peer stalls; reader drop with a full queue, credit after close, rekey mid-flood, a
   tiny-packet flood and credit starvation do not close or wedge anything; flag off behaves as upstream; no idle
   wake-ups.
6. **Cleanup without an ambient runtime (R1 B4).** `connect` captures the tokio runtime handle; `Connection`, channel
   writers, streams and forwards use it in `Drop`, so a tab closed on the UI thread still sends DISCONNECT/CLOSE (with
   timeouts). Dropping the `connect()` future cancels a pending host-key prompt inside russh's session task.
7. **Broker interface (R1 M2).** `Prompt` carries the hop's verified host key and status; `Broker::outcome` reports
   Accepted/PartialSuccess/Rejected for every used answer; `Broker::notice` delivers the banner (also on failure) and the
   agent "signing / touch your key" state; `Answer::SkipKey` skips an encrypted key. `Prompt::may_release_stored_secret`
   is the engine half of the stored-secret rule (target hop, password kind, attempt 1, host key Known).

## What stays on the system-ssh path (SSH-016, P1) vs native
| Capability | Native (`crates/ssh`) | System OpenSSH |
|---|---|---|
| Broker prompts per hop, stored-secret release policy | yes | askpass adapter only (B2–B4 limits) |
| Host-key store we can see and pin | yes | OpenSSH's own, opaque to us |
| One transport for shell + exec + SFTP + forwards | yes, all OSes | ControlMaster: macOS/Linux only |
| ProxyJump | yes (`direct-tcpip` chain, per-hop verification) | yes |
| `~/.ssh/config` full semantics (`Match exec`, `ProxyCommand`, `CanonicalizeHostname`, …) | no (explicit config only) | yes |
| GSSAPI/Kerberos | no (russh has the hook; no adapter yet) | yes |
| FIDO/`sk-` keys | only through an agent (untested) | yes, direct |
| PKCS#11 / smart cards | only through an agent | yes |
| `@cert-authority` host certificates | refused for now | yes |
| Legacy algorithms | off; first per-hop switch (`rsa_sha1_user_sig`) exists, the rest of SSH-015 not yet | per `~/.ssh/config` |
| ProxyCommand / SOCKS / HTTP proxies | not yet (SSH-010) | yes |
| X11 forwarding | yes (SSH-018: untrusted by default via `xauth`, trusted from Xauthority; fake cookie checked before anything reaches the X server; ends with its shell) | yes (`ForwardX11Trusted` set explicitly) |
| Agent forwarding, remote/dynamic forwards | not yet | yes |

## Migration plan
1. **Now (this ADR):** the engine crate with tests; nothing in the app uses it yet. `connect.rs` and `crates/files` are unchanged.
2. **Native first where the app needs the broker or forwards:** new sessions that use stored credentials, sessions on
   Windows, the Files panel and tunnels go native. `crates/files` keeps its API and swaps the `ssh -s sftp` child for
   `Connection::open_sftp_stream()` on the pane's own connection (so still no second sign-in).
3. **System ssh as fallback**, per session and automatic only with a visible reason: sessions imported with directives the
   native engine does not support (GSSAPI, `ProxyCommand`, `Match exec`, PKCS#11, `sk-` keys without an agent, host
   certificates) are marked "OpenSSH transport" in the identity strip, and the user can switch a session either way.
4. Before step 2 ships: the R1 "safe to wire" checklist (SSH_ENGINE_R1 §3; status in the response file), the in-pane
   broker cards (UI_SPEC §3/§11), a 3-hop fixture, IPv6 and dead-peer keepalive fixtures, and Windows verification of
   agent pipe/Pageant. Tunnels additionally wait for the consumer-driven window fix (point 5).

## Consequences
- The crate is runtime-neutral beyond tokio: callers own the runtime (the Files engine already runs its own); `connect`
  must be called inside it, and cleanup then works from any thread.
- `Connection::closed()` resolves with a reason when any hop's transport ends; forwards stop with it (no polling).
- Known limitations, recorded in features.toml: no publickey "query" before asking a passphrase (russh lacks it), TCP
  connect is sequential over resolved addresses (no happy eyeballs), OpenSSH itself does not take our file lock, the
  in-crate timeout pauses while a broker prompt or an agent signature is pending (agent signatures have their own
  120 s cap), the known_hosts file is re-read on every connect (no cache yet; needs a benchmark first).

## Step 2, first increment: terminal tabs (2026-11-27)
- **Opt-in per session** (`Entry.ssh.engine`): System stays the default on macOS/Linux, Builtin is the default on Windows
  (no ControlMaster there). Sessions whose options the engine can't honour (agent forwarding, remote command; X11 until SSH-018) are
  refused with the reason, never silently degraded; compression is reported as unused.
- **Threads:** one process-wide tokio runtime with 2 workers (`myxterm_sshterm::runtime`) carries every built-in
  connection; each tab's connect runs on its terminal session's reader thread (`Session::spawn_stream`), which then
  reads the shell with `block_on`; its writer thread writes and resizes the same way. No thread per tab beyond the two
  the stream session already has; idle workers park (0 % CPU).
- **Broker:** `crates/sshterm::UiBroker`, a bounded queue (16) of requests to the pane and a oneshot per card. A closed
  pane drops the queue, which cancels pending cards and the connect itself.
- **Not yet:** splits, duplicates, Files and tunnels reuse the pane's `Connection` (each built-in pane signs in on its
  own today); Files over `open_sftp_stream()` needs `crates/files` to accept a stream instead of spawning `ssh -s sftp`.
