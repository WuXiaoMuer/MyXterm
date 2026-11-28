# FTP/FTPS back end + two-panel Commander tab: Fable review, round 1

Author: Fable (independent reviewer, `claude-fable-5-2`). Date: 2026-11-28. Gates: SFTP/transfer, UI design (CLAUDE.md §6).
Covers PROTO-006, SFTP-005, XFER-002/102/103 and the owner requests "FTP as well as SFTP" and "Total Commander, two panels".

**Method.** Source and document reading only (`crates/files/src/lib.rs`, `apps/desktop/src/files_panel.rs`, `crates/sessions`,
`Cargo.lock`, `deny.toml`, UI_SPEC §3/§5/§6, PREMIUM_R1, ADR-0006, GAP_ANALYSIS G26). Nothing was compiled or run. Statements
about `suppaftp`, rustls session resumption and specific FTP servers come from my knowledge of them, **not from a test in this
repo**; each is marked "to verify" and has an acceptance test in §6. Host names are placeholders. While I was reading, a
merge (`feature/sftp-builtin-auto`, conflicts open) changed `crates/files` and `files_panel.rs` in the working tree: line numbers
are from that state and may move; M4 and M5 take the new `Transport::Channels` into account.

Severity: **blocker** = must be settled before the code it concerns is written or shipped; **major** = before the feature is
called done; **minor** = when touching the code.

## 1. Verdict

**Approve the direction, reject the order and three details.** A Commander tab and an FTP back end behind one integrity layer
are right. But the proposal starts with the riskiest part (a trait refactor of integrity-critical code plus a new network
protocol) and treats the Commander as a view. The engine today cannot copy a folder, the transfer queue lives inside one
panel, and a files-only SFTP session has no way to sign in. Ship the Commander over the SFTP you already have first.
Alternative A (dock "wide mode") and B (`curl`/`lftp`) are rejected; C is out of scope (§3 Q5).

## 2. Findings

### Blockers
**B1. FTP command injection through file names.** FTP is a line protocol. A name containing CR or LF (legal on Unix, and on
the local side for uploads) turns `STOR <name>` into two commands (`…\r\nDELE important`). Every path sent on the control
channel must be refused if it contains CR, LF or NUL: refused, not escaped. A byte 0xFF must be doubled (Telnet IAC) on
non-UTF-8 connections. One function builds every command line; a unit test proves no other code writes to the socket.

**B2. `LIST <path>` is option injection.** Most servers hand the argument to an `ls`-like parser, so a folder named `-R` or
`-la /etc` changes the listing. Never pass a path to `LIST`/`NLST`. Use `MLSD <path>` when FEAT offers it; otherwise `CWD <abs path>`
then bare `LIST`. Always absolute paths; no code may depend on the server's current directory except that one pair, done under
the connection lock.

**B3. The data-connection address is chosen by the server.** A PASV reply carries an IP and port. Connecting to it as given lets a
hostile or compromised server make the client open connections to hosts inside the user's network (the passive form of the
bounce attack), and it is also what breaks behind NAT. Rule: try `EPSV` first (port only); with `PASV` **ignore the IP and use the
control connection's peer address**. "Use the address the server reports" is a per-session opt-in, off by default, and shows the
address before first use. If the chosen crate cannot enforce this, it is not the crate (Q5).

**B4. No opportunistic or partial TLS.** (a) If `AUTH TLS` fails, the connection fails. No "FTPS if available", no one-click
"connect unencrypted" in the error: an attacker on the path can strip the reply, and that button is what they want pressed.
(b) `PROT P` is mandatory; a server that refuses it (control encrypted, files in clear) is refused, and never labelled FTPS.
(c) `CCC` is never sent. (d) The data connection is verified against the same certificate or pin as the control connection.

**B5. The refactor must not weaken SFTP.** `download`/`upload`/`commit_remote` (about 1,500 lines) are written directly against
`russh_sftp::SftpSession` and verify **by handle** (FSTAT/FSETSTAT on the open file, local dev/ino). That was round-1 blocker B1 of
`PTY_TAP_AND_FILES_R1`. A lowest-common-denominator `RemoteFs` (path-only, because FTP has no handles) would reintroduce it.
The trait must keep an associated handle type and report capabilities; the trait extraction lands as its own commit with **zero
behaviour change and the existing engine tests unmodified**, before any FTP code exists.

**B6. Direct-to-final-name upload is never silent.** Many FTP servers on network gear have no `RNFR/RNTO`, hide or forbid
dot-names, or lack flash space for two copies of a firmware image. Temp + rename then fails. The fallback (STOR straight onto
the final name: an interrupted upload destroys the old file) must be an explicit choice on a card naming host and path, never
automatic, never remembered for PROD, and reported as `Commit::Direct` ("written in place, not atomic").

### Major
**M1. Folder copy does not exist.** `download` returns "folders can't be downloaded yet" (`download` in `lib.rs`). F5 on a folder is the
main thing a commander does. Needed in the engine first: recursive walk (never following symlinks, depth and entry caps like
`MAX_DELETE_*`), empty folders, a batch with one summary, per-file conflict cards with apply-to-all, and a queue that is not
capped at 1,000 files by enqueueing lazily (walk as a stream, bounded look-ahead) instead of refusing big trees.

**M2. The queue belongs to the connection, not to a view.** `FilesPanel` owns `client: Files`, `active`, `history`, `conflicts`
(`files_panel.rs:335-`). A Commander beside a Files dock on the same connection would mean two engines, two queues and two
conflict policies against one host. Extract a per-connection model entity (engine handle, queue, history, conflict cards,
checksum setting). Dock and Commander both observe it. A conflict is answered once and shown where focus is.

**M3. Do not grow `files_panel.rs` (4,048 lines) or copy it.** Extract a `FileList` component (virtualized rows, sort, selection,
path bar, breadcrumbs, inline rename, cards) with a small data-source interface. The dock becomes one `FileList`; the Commander
is two. Otherwise every safety fix has to be made three times and one will be missed.

**M4. "SFTP as a files-only session" has no auth path yet.** Both transports ride on a tab that already signed in: the OpenSSH
master (`ControlMaster=no`, `BatchMode=yes`, by design "never authenticate here") and the built-in engine's `Channels` (the
tab's connection, held weakly). Without a terminal nobody answers the password/OTP/host-key prompt. A standalone SFTP kind
needs the built-in engine to own a connection for the Commander, with the auth broker's card in the remote panel (UI_SPEC
§3.6). Until then: "Open in Commander" from an SSH tab only. Do not add a hidden PTY to fake it.

**M5. Windows.** The OpenSSH transport spawns `/usr/bin/ssh`; on Windows the remote side exists only through the built-in
engine's `Channels`, which is unmerged and unmeasured there: "not verified". The local panel needs the drive list, UNC, `\\?\`
long paths and reserved names; `windows_safe_name` applies to downloads. Do not mark SFTP-005 done from macOS alone.

**M6. FTP names are bytes; `FileEntry.name` is a `String`.** On a server without `UTF8` in FEAT a lossy conversion makes rename
and delete address a different name than the one shown. Keep the raw bytes beside the display string and use the bytes for
every command; in v1 a name that is not valid UTF-8 is listed (escaped) but its actions are disabled with the reason.

**M7. Listing times from `LIST` are approximate** (no year or no time, server-local zone). "Newer only" and the conflict card's
"modified" must use exact times (MLSD/MLST `modify`, or `MDTM`). Without them, "Newer only" is disabled for that connection and
the card says "time not exact". Conflict decisions use a per-file `MLST`/`SIZE` probe, never the (possibly truncated) listing.

**M8. F6.** UI_SPEC §6 (RF-4) reserves F6/Shift+F6 for region cycling outside terminals; the proposal maps F6 to Move. Decide
it in the spec, not in code (Q4 gives my recommendation). Also: MacBooks need Fn for F-keys and have no Insert key, so every
F-key action needs a non-F alias and a visible button.

**M9. Move is copy, verify, then delete; the delete is on the source side.** Moving *from* a PROD remote deletes on PROD: second
press, no Enter default. The source is deleted per file only after that file's verified commit; a folder is removed only if
every child succeeded; a partial move ends as "moved 41 of 44, 3 left in place", never as an error with silent leftovers.
With `Verified::Size` only (plain FTP), Move states that the source will be deleted after a size check only.

**M10. Local is not harmless.** F8 in the local panel deletes the user's files. Use the OS trash where it exists (Finder Trash,
Recycle Bin, XDG trash) and say "moved to Trash"; where it does not (network volumes), confirm as permanent with the count.
Local listings run off the UI thread, streamed and virtualized; refresh on demand and after own operations (no polling, §4).

**M11. One control connection means browsing freezes during a transfer** (the SFTP engine does not). Use at most two logins per
FTP session (browse + transfer), bounded and stated; if the second is refused (per-IP limits are common), fall back to one and
show "browsing paused while transferring" rather than queueing clicks.

**M12. Keepalive vs "idle means 0 %".** No NOOP timer. Enable OS TCP keepalive on the control socket; if the server has dropped
an idle session, re-login on the next user action (non-PROD) or show the reconnect bar (PROD: no auto-reconnect, UI_SPEC §5).

### Minor
- m1. Redact `PASS`/`ACCT` arguments in every log, trace and error string; test it.
- m2. Anonymous login sends a fixed password (`anonymous@`), never the user's e-mail or host name.
- m3. `ftp://user:pass@host` in paste-to-connect: the password is removed before it reaches history, the box or a session
  file; offer "save to keychain".
- m4. Server replies: line cap 4 KiB, multi-line reply cap, read timeouts; greeting text is untrusted and shown escaped.
- m5. Control characters, bidi overrides (U+202E …) and leading/trailing spaces in names must be made visible in both
  panels and on every card. I found no such escaping in `files_panel.rs` by search; verify for SFTP too.
- m6. `Kind` is serde `snake_case`: check what an older build does with `kind = "ftp"` before adding it (skip the row, never
  open it as SSH).
- m7. Active mode needs a non-loopback listener (CLAUDE.md §5: loopback by default). Not in v1 (§4).

## 3. Answers

### Q1. Trait boundary and honest degradation
`RemoteFs` = **mechanism only**: `list` (stream), `stat`/`lstat`, `open_read`, `create_temp` → `Handle`, `write`, `finish(handle)`
→ what the server reports for that handle, `commit_free(part, target)`, `commit_replace(part, target)`, `remove`, `rmdir`, `mkdir`,
`rename`, `set_times`, `set_mode`, `hash(path|handle)`, plus `caps()`. The **integrity layer** (written once) owns: temp names,
the walk, `decide`/`same_state`, the conflict protocol, which commit to attempt, verification policy, cleanup, and the
`Verified`/`Commit` values. A back end never retries by overwriting, never picks a policy and never says "done". SSH `exec`
hashing (ADR-0006) moves behind `hash()` of the SFTP back end. Enum dispatch or generics; the choice is not important.

`Caps`: `exclusive_create`, `verify_by_handle`, `noclobber_commit {Link, CheckedRename, None}`, `atomic_replace`, `hash {Sha256, None}`,
`exact_mtime`, `set_mtime`, `set_mode`, `lstat`, `concurrent_ops`, `utf8_names`.

| Guarantee | SFTP today | FTP/FTPS | Shown as |
|---|---|---|---|
| Temp cannot collide | exclusive create | 128-bit random name + probe; no O_EXCL | nothing (practically equal) |
| Bytes verified are the bytes written | by handle | by path: a third party with write access can swap the temp | "size verified" row detail: "checked by name" |
| Commit onto a free name | hardlink (no clobber) | probe then `RNTO`: window; many servers overwrite silently | `Commit::Rename`: "checked just before; not guaranteed" |
| Replace | posix-rename, atomic | `RNTO` over the file where allowed, else aside-and-restore, else B6 | as today, or "written in place, not atomic" |
| Content check | SHA-256 via exec | SHA-256 only if FEAT has `HASH` (SHA-256) or `XSHA256`; else size (+ exact mtime) | "SHA-256 verified" / "size verified (server has no checksum)" |
| Optional strong check | — | read back and hash (doubles traffic; opt-in per transfer or session) | "verified by reading back" (`Verified::ReadBack`) |
| Text mode (XFER-103) | n/a | sizes differ by design | "not verified (text mode)" (`Verified::None{reason}`), amber |
| Transit integrity | SSH MAC | TLS; **none** on plain FTP | strip: "unencrypted" |
| mtime / mode kept | yes | only with `MFMT` / `SITE CHMOD` | "time not preserved" in the row detail |

MD5/CRC replies (`XMD5`, `XCRC`) are not a "checksum verified" in v1. Downloads keep full local guarantees on either back end.
Resume (`REST`) is not in v1: a retry starts again.

### Q2. FTPS in v1
- **Validation**: rustls with the platform verifier (OS trust store, so enterprise CAs work), name check against the host the
  session names (an IP needs an IP SAN). TLS 1.2 minimum; a device that only speaks older TLS gets "not supported", with no
  fallback to plain.
- **Self-signed / private CA**: the host-key model, not a browser "continue". A card shows the validation error, subject, SANs,
  validity and the SHA-256 of the certificate; "Trust this certificate for host:port" has no default button and stores a pin
  (a known-certificates file beside known hosts; not a secret). A pinned certificate that **changes** is a hard stop with old and
  new fingerprints and no "accept once" (UI_SPEC §3.6). A pin never widens to other hosts.
- **Session reuse on the data channel**: must be in v1. vsftpd, ProFTPD and FileZilla Server require it by default, so FTPS
  without it fails on the commonest servers. With rustls this means one shared client config and session store and the same
  server name on both connections. *To verify*: TLS 1.3 tickets are single-use in rustls and servers differ in what they
  accept as "the same session"; if a fixture fails under 1.3, cap that connection at TLS 1.2 and record the measurement.
- **Passive**: `EPSV` then `PASV` with the IP ignored (B3). IPv6 control connection: `EPSV` only.
- **Explicit FTPS** (`AUTH TLS`, `PBSZ 0`, `PROT P`) is v1. **Implicit (990)** is cheap after that but doubles the fixture matrix:
  v1.1. **Active mode**: not v1; when added it binds only the control connection's local address, accepts one connection from
  the server's address only, with a timeout, and the editor explains the firewall prompt.

### Q3. Plain FTP
The model is right and matches Telnet (`crates/telnet::CLEARTEXT`). Three session-editor choices: **FTPS (explicit TLS)**,
default; FTPS implicit (v1.1); **FTP: unencrypted**, with the same sentence style as Telnet ("your password and files cross
the network in clear text"). Shown: "unencrypted" plate on the session row and tab, the remote panel's identity header in the
warning colour with the word (form, not only colour), and on first connect of a saved session a card with no default button
before the password is sent. After that the header carries it; no per-connect nagging, except PROD, where every connect
confirms. Policy can disable plain FTP. Saving the password of a plain-FTP session to the keychain is allowed; the card says
it will be sent in clear each time. Never auto-fill a credential shared with an SSH session into plain FTP without that card.

### Q4. Commander UX
- **A tab, not a dock mode** (reject A): UI_SPEC §3.7 "tools are tabs"; a 340 px dock stretched to two panes would resize the
  terminal (forbidden: overlays never resize terminals) and mix follow-terminal logic with a two-sided view. One model (M2),
  two views. The dock keeps its job: a quick look beside the terminal.
- **Layout**: two equal panels, local left, remote right (not swappable in v1: a fixed side is a safety property). Each:
  identity header (36 px), path bar with breadcrumbs, column header, virtualized list, status line (selection count and
  size, free space where known). One shared queue strip at the bottom; conflict and confirm cards are inline above it, full
  width, so both identities fit. A function bar at the bottom shows F5 Copy · F6 Move · F7 New folder · F8 Delete with keycaps
  (PREMIUM_R1 §5.11), which is also the mouse and discoverability route.
- **Identity**: remote header is the non-hideable strip (user@host, hop chain, environment plate, `SFTP`/`FTPS`/`FTP unencrypted`,
  confidence). Local header says "This computer" in the reserved neutral local colour (UI_SPEC §4). A Commander opened from
  an SSH tab says "uses the connection of tab ‹name›"; when that tab closes, the remote panel shows disconnected and running
  transfers fail visibly. It never reconnects on its own to something else. Closing a Commander with transfers confirms.
- **Focus**: exactly one active panel. Active = accent focus line on the header (PREMIUM_R1 part 4) plus full-strength selection;
  inactive = selection outline only. Never by colour alone (HC theme: 2 px outline).
- **Keys** (list focused): Tab switches panel · Enter opens · Backspace or the existing Parent chord goes up · Space or Insert
  toggles mark and moves down · Shift+arrows extend · Cmd/Ctrl+A · F5 copy to the other panel · F6 move · F7 new folder · F8
  or the existing Delete chord · F2 rename (already shipped; Total Commander's Shift+F6 is not copied) · Cmd/Ctrl+R refresh ·
  Cmd/Ctrl+L path · typing jumps to a name. F3/F4 (view/edit) wait for SFTP-006. Each F-key action also gets one
  non-F chord chosen from the free set in R1 §4.2 (I did not check that table for clashes), shown in the function bar.
- **F6** (M8): amend UI_SPEC §6: "in a Commander file list F6 is Move; Shift+F6 still cycles regions, and Cmd/Ctrl+F6 cycles
  forward everywhere." Reason: the owner asked for Total Commander by name and F6-as-move is its strongest habit; all
  regions stay reachable. If the amendment is not wanted, Move is Shift+F5 and the bar says so. Tab stays inside the two
  lists; toolbars are reached by region cycling and their own chords (a11y gate: every control reachable, tested).
- **Direction is the hazard.** F5/F6 always act from the active to the inactive panel and always open a card: "Copy 3 items
  (12.4 MB) from ‹identity + path› to ‹identity + path›", arrow drawn in the direction of the panels, policy shown. Non-PROD: Enter
  runs it. Target or (for Move/Delete) source on PROD: PROD plate, no Enter default, second press, as in the dock.
- **Drag** between panels is an alias of F5 (same card), never a different code path; drop on a folder row targets that
  folder and the card says so. Drag to and from the OS: later.
- **Narrow** (< about 720 px content): one panel visible, a two-segment switcher (PREMIUM_R1 §5.7) labelled with both
  identities; Tab still switches; F5's card still names both sides. Columns drop in the order perms, modified, size.
- **States**: empty folder, loading (streamed rows), error with the previous listing kept, disconnected, permission denied,
  truncated listing, long names (middle ellipsis as in the dock), 100k rows.

### Q5. Crate, licence, alternative B
- **Recommendation**: a new `crates/ftp` (protocol only: no UI, no vault; credentials arrive through a callback as
  `vault::Secret`). Time-box a spike with `suppaftp` (MIT OR Apache-2.0 as I know it, which fits `deny.toml`; tokio + rustls features
  exist in recent majors, *to verify at pin time*). Adopt it only if all hold: (1) B3 enforceable, (2) data-channel TLS
  resumption passes the vsftpd and ProFTPD default fixtures, (3) `PROT P` cannot be skipped, (4) listings are available as a
  bounded stream, not a `Vec` of all lines, (5) no `native-tls`/`openssl-sys` enters the graph, (6) binary-size delta recorded.
  If any fails, write the control channel ourselves on `tokio` + `tokio-rustls`: it is on the order of 1 kLoC and gives full
  control of exactly the parts that matter. **Either way the MLSD/LIST parser and the command builder are ours** (B1, B2, M6, Q6).
- TLS provider: `aws-lc-rs` is already in `Cargo.lock`; use it for rustls rather than adding `ring`. *To verify* with
  `cargo tree`/`cargo deny` (not run here): `rustls`, `tokio-rustls` and the platform verifier are not in the lockfile today.
- **B rejected.** `lftp` is GPL and absent on Windows/macOS. System `curl` differs by OS in version and TLS back end (session
  reuse is weakest exactly on Windows), needs the password in a config stream per process, has no persistent session for
  browsing, and still leaves the listing parser and every integrity step to us. It moves the risk; it does not remove it.
- **C**: irrelevant for v1. Passive data connections do not survive a single port forward; a later jump-host route (TUN-101)
  needs SOCKS and must resolve the data address through the proxy.

### Q6. Threat model additions
Beyond B1–B4, B6, M6, M7:
1. **Listing parser** = untrusted input: MLSD facts only from an allow-list (`type`, `size`, `modify`, `perm`, `unix.mode`);
   LIST fallback accepts Unix and DOS forms only; an unparseable line becomes a counted "unrecognised" row, never a guess.
   Caps: 4 KiB per line, 100k entries (the budget's listing size), then a "truncated" banner. Fuzz target in CI.
2. **Names**: reject empty, `.`, `..`, any `/` or `\`, NUL; MLSD `cdir`/`pdir` rows are dropped; a LIST name containing ` -> ` is
   split only when the type flag is `l`. Downloads go through `local_name`/`windows_safe_name` as today.
3. **Symlinks**: FTP has no lstat/realpath, so the `still_this_dir` re-check of `remove_tree` cannot be done. Recursive delete and
   recursive copy never descend into an entry typed as a link, keep the 10k/64 caps, and the residual race (a folder swapped
   for a link between listing and `CWD`) goes into the threat model as accepted, with recursive delete on **PROD over FTP**
   limited to an explicit per-folder confirmation showing the count.
4. **Data-connection theft**: in passive mode anyone who reaches the port first gets the file. TLS with session reuse closes
   it; on plain FTP it is part of what "unencrypted" means: say it in the docs, not in the UI.
5. **Credentials on the wire** (plain FTP), and **password reuse**: covered by Q3. Secrets never in session files, exports,
   logs, crash reports or the queue history (m1, m3).
6. **Downgrade/strip**: B4. **Bounce via PORT**: no active mode in v1 (m7).
7. **Resource bounds**: reply caps (m4), two connections (M11), bounded queue look-ahead (M1), 256 KiB chunks, no whole file
   in RAM, cancel closes the data socket and deletes the temp (a failed delete lists the leftover by name).

### Q7. Order
1. **Commander over existing SFTP**, opened from an SSH tab: per-connection model (M2), `FileList` (M3), local panel, F5 for
   files and folders (M1), F7, F8, F2, cards with both identities, narrow mode. No trait, no FTP, no new dependency. This
   answers the owner's "two panels" request and closes SFTP-005 on macOS (Linux/Windows per M5).
2. **`RemoteFs` extraction**, zero behaviour change (B5).
3. **`crates/ftp`**: spike and crate decision (Q5), explicit FTPS + plain FTP, session kind "FTP", fixture matrix.
4. Standalone "SFTP" session kind once the built-in engine and auth broker carry it (M4). Then implicit FTPS, F6 move if it
   did not fit in step 1, text mode (XFER-103), active mode last.

## 4. v1 scope

**In (step 1, Commander/SFTP):** Commander tab from an SSH tab · fixed local-left/remote-right · shared connection model with
the dock · `FileList` component · folder copy both ways with caps · copy/new folder/delete/rename · confirm card with both
identities, PROD second press · local delete to Trash · function bar + aliases · narrow single-panel mode · dark/light/HC.
**In (step 3, FTP):** explicit FTPS with platform validation and pinning · plain FTP as an explicit stored choice · EPSV/PASV
with ignored IP · data-channel session reuse · MLSD, strict LIST fallback · UTF8 when offered, raw-byte names · binary mode only ·
temp + rename with honest labels, B6 card · SHA-256 only via `HASH`/`XSHA256`, else size · keychain-only passwords, anonymous ·
two connections max · TCP keepalive only.
**Out of v1:** implicit FTPS · active mode · resume · text mode · read-back verify (v1.1) · standalone SFTP kind (M4) · swap
panels · drag to/from the OS · F3/F4 · compare/sync (SFTP-103) · FXP server-to-server (never: it is the bounce attack) ·
proxy/jump for FTP · TLS below 1.2.

## 5. PROTO-006 needs acceptance criteria
The row has none. Write them from §6 before coding, and raise the tier only by owner decision (it is P2 in `features.toml`;
the owner's question suggests P1; record it in `ACCESS_STATUS.md` → Decisions).

## 6. Acceptance tests

Fixtures: vsftpd (`require_ssl_reuse=YES`), ProFTPD (default TLS options), pure-ftpd and one Windows-style server (DOS listing, no
overwrite on rename) in Linux CI containers; a scripted in-process hostile server for protocol tests. No local Docker builds
on the dev Mac. Anything not run on a platform is recorded "not verified".

Commander (step 1)
1. Keyboard only: open from an SSH tab, Tab to remote, mark 3 files and a folder, F5, confirm, all arrive; SHA-256 equal.
2. Folder tree with empty folders, a symlink loop, and 20k files: copied with bounded memory; the loop is not followed; the
   UI thread never blocks (frame budget test); cancel stops within one chunk and leaves no temp files.
3. Dock and Commander on one connection show the same queue; a conflict answered in one disappears in the other.
4. PROD target: the card names host and path, has no Enter default, needs the second press; Enter-replay does nothing.
5. Move from PROD remote: source deleted only for verified files; an injected failure on file 3 of 5 leaves 3–5 in place.
6. Local F8 moves to the OS trash; on a volume without trash the card says permanent.
7. No background event (transfer done, listing arrived, disconnect) moves focus or the active panel (invariant test).
8. 600 px wide: one panel + switcher, both identities named; F5 card unchanged. Visual regression in dark, light, HC.
9. Closing the SSH tab under a Commander: remote panel "disconnected", transfers failed with reason, no reconnect.

Trait (step 2)
10. Every existing `crates/files` test passes with no test edited; the two-engines-one-name and injected-fallback tests included.

FTP (step 3)
11. Names with CR, LF, NUL: refused locally; the hostile server's command log shows exactly the expected lines (B1).
12. Folders named `-R`, `-la`, ` leading space`: listed and entered correctly; no `LIST` line carries an argument (B2).
13. PASV reply pointing at another address: the client connects to the control peer only; a listener on the bogus address
    sees no connection (B3).
14. `AUTH TLS` rejected or stripped by a proxy fixture: connection fails; no password is sent; no downgrade control exists (B4).
15. `PROT P` refused: connection fails. Data-channel certificate differing from the control one: transfer fails.
16. Self-signed: card without default button; pin stored; changed certificate is a hard stop showing both fingerprints.
17. Session reuse: upload and download 1 MiB + listing on vsftpd and ProFTPD defaults. Record the TLS version used.
18. Random binaries 0 B, 1 B, 1 MiB (4 GiB + 1 where CI allows): identical SHA-256 after transfer; label is "SHA-256 verified"
    only on the server with `HASH`, "size verified (server has no checksum)" elsewhere.
19. Kill the data connection mid-upload: destination file byte-identical; temp removed or listed as leftover.
20. Target appears during upload on a server whose `RNTO` overwrites: detected by the probe in the test's deterministic
    ordering; the residual window is documented, and the row says `Rename` semantics.
21. Server without rename: the B6 card appears; declining leaves nothing changed; accepting reports "written in place".
22. Non-UTF-8 names on a server without UTF8: shown escaped, actions disabled, neighbours unaffected (M6).
23. Listing fuzz (CI) + 1,000,000-line and 1 MiB-line listings: memory bounded, banner shown, UI responsive.
24. LIST-only server: "Newer only" disabled with the reason (M7).
25. Password appears in no log, trace, error, session file or export (grep test with a canary value); anonymous sends the
    fixed string.
26. Plain FTP: plate and header say "unencrypted" in all three themes; first connect shows the card before `PASS`.
27. Idle FTP Commander for 10 minutes: 0 app wakeups from the FTP crate; next action re-logs in (non-PROD) or shows the bar (PROD).
28. `cargo deny check` green; no `native-tls`/`openssl-sys`; binary-size delta recorded in the PR.
