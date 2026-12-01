# ADR-0011: SCP fallback speaks the protocol itself, on the terminal's own connection

Status: accepted (2026-11-29; amended after design review SCP_FALLBACK_R1 the same day). Feature: SFTP-002.
Regressions: REG-003, REG-016, REG-017.

## Context
Many routers, switches and appliances run an SSH server with `scp` but no `sftp` subsystem. The Files panel used to
stop at "This device has no SFTP". SFTP-002 asks for single-file upload and download over SCP on such devices, with
the terminal untouched, hostile file names handled, and byte-identical transfers.

Two ways to do SCP exist for a tab on the system OpenSSH engine: run the local `scp` binary (with `-O` for the legacy
protocol and the tab's ControlPath), or speak the SCP/rcp protocol ourselves over an exec channel. Built-in-engine tabs
have no local binary to run, so they need the second way anyway.

## Decision
- **One protocol implementation, ours** (`crates/files/src/scp.rs`), for both engines. It is a back end of the
  existing `RemoteFs` boundary, so the integrity layer (conflict questions, local temporary file + verify + commit,
  progress, cancel, the bounded queue) is shared with SFTP and FTP.
- **Transport**: every SCP operation is a new exec channel on the connection the terminal already signed in:
  `Channels::open_exec` (a new session channel on the built-in engine's connection) or `ssh -T -a -x
  -o ClearAllForwardings=yes -o RemoteCommand=none -o ControlMaster=no -o BatchMode=yes … -- <dest> <command>` through
  the tab's control master (system OpenSSH). Before every system-ssh SCP channel the master is checked
  (`ssh -O check`); if it is gone the operation is refused, because ssh would otherwise fall back to a new direct
  connection (a second sign-in). No host-key prompt, and a separate channel from the shell (REG-017).
- **Fallback trigger**: only a refused/missing SFTP subsystem (or a failed SFTP handshake) switches to SCP mode
  (`Event::NoSftp`, then `Event::ScpMode`). A failed sign-in never does: the engine never gets that far.
- **Remote command**: `scp -f <path>` / `scp -t <path>`, built from constants and one quoted path. The quoting is
  for **POSIX shells and device CLIs** only. Plain paths (`[A-Za-z0-9_@%+:,./-]`, not starting with `%`, which fish
  expands) pass unquoted so device CLIs (`flash:/x.bin`) still understand them; anything else is single-quoted with
  `'` as `'\''`. Device CLIs don't understand quotes, so paths with spaces don't work there (they fail, nothing is
  interpreted). When the server identifies as Windows OpenSSH (built-in engine: its SSH identification line), whose
  `cmd.exe`/PowerShell don't follow POSIX quoting, only plain paths are sent and everything else is refused. On the
  system-OpenSSH engine the server software isn't known, so this check doesn't apply there. Paths with control characters (newlines), `\` (fish reads it inside quotes) or `!`
  (csh/tcsh history expansion, observed with `tcsh -c`) and paths starting with `-` are refused, not sent. A test runs
  the quoted words through every shell on the machine (sh, bash, zsh, dash, ksh, tcsh, csh, fish when installed).
- **Untrusted replies**: control lines are capped at 4160 bytes; `C`/`D`/`E`/`T` records are parsed strictly (four
  octal mode digits, decimal size ≤ 20 digits, a name that is not empty, `.`, `..`, has no `/` and no control
  characters); never more data than the record announced; device messages are stripped of control characters before
  display; a 30 s idle timeout on every step and every chunk.
- **No `-p`**: times are not requested or sent, for compatibility with device scp servers that don't implement it.
- **Uploads are in place** (SCP has no temporary name and no rename): onto a name the device reports free the
  upload is written directly. "Free" is decided only by the device's own words (the path is removed from the message
  and only the text after the last `": "` counts), and checked again strictly right before the write. A name for which
  the device sent a file record stops with `Event::NeedsDirectWrite` before anything is written and needs an explicit
  "Replace in place" (no default button; the answer names the transfer, never a list position). Any other answer
  (a folder, "not a regular file", a refusal, a timeout) refuses the upload: `scp -t <folder>` would write inside the
  folder. An interrupted in-place upload says the file may be incomplete; SCP can't remove it.
- **Verification**: with checksums on (default), an upload is read back over a second `scp -f` and its SHA-256
  compared ("SHA-256 verified (checked by name)"); a download is hashed locally and compared with a read-back of the
  remote file ("SHA-256 verified"). An upload whose read-back fails (or with checksums off) ends as **"written, not
  verified"** with the reason, never "size verified": the only size SCP has is our own count and one ack byte.
  No remote command other than `scp` is ever run in SCP mode.
- **Timeouts**: 30 s per control line as a whole (not per byte), 60 s for the whole source handshake, 30 s idle per
  data chunk, 120 s for the device's final answer and for flushing the last bytes, 10 s for closing the channel.
- **Change detection is size-only** (no `-p`, so no times): "changed since it was checked" compares sizes.
- **Scope**: single files only. No listing (the panel asks for a typed path), no recursive `-r`, no delete/rename.

## Consequences
- The local `scp` binary is never run, so its option parsing and its own handling of remote names are not in the
  trust path; the same parser checks replies on both engines.
- A transfer costs several short exec channels (probe, transfer, read-back; downloads also re-probe for changes).
  On slow device CLIs this adds seconds per file; measured cost on real devices is not known yet.
- Not verified: the system-OpenSSH path end to end (no test sshd in the harness; the built-in path is covered against
  the in-process server with the machine's real `scp`), real network devices, Windows and Linux.
