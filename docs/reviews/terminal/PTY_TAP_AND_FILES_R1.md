# PTY tap + OSC 7, and Files integrity / conflicts / operations: Fable review, round 1

Author: Fable (independent reviewer, `claude-fable-5-2`). Date: 2026-11-27. Gate: terminal engine, SFTP/transfer (CLAUDE.md §6).

**Method.** Source reading only. Nothing was compiled or run, so every finding is derived from the code and from the
vendored sources of `alacritty_terminal 0.26.0` and `russh-sftp 4.0.0`; none is confirmed by a test. Where a finding
depends on the behaviour of a third-party program (fish, non-OpenSSH SFTP servers) that is said in the finding.
Host names below (`web01`, …) are placeholders.

**Verdict.** The PTY tap is sound and can stay as an interim design. The Files engine is **not release-ready**: three
blockers (B1–B3), two of them on by default.

Severity: **blocker** = must be fixed before a release that ships the feature; **major** = fix before the feature is
called done; **minor** = fix when touching the code.

---

## Blockers

### B1. Shared, predictable temp name + "delete the leftover" + verify-by-path = another transfer's bytes committed as "done"
`crates/files/src/lib.rs:1475-1503` (`create_local_part`), `:1506-1531` (`create_remote_part`), `:1741`, `:1779`, `:1794`, `:1837`, `:1862`, `:1894`;
`apps/desktop/src/files_panel.rs:479` (checksum off by default), `:827` + `:1274` (every session downloads into the same `~/Downloads`).

The temp name is `<final>.myxterm-part`, the same for every transfer of that name. If it already exists as a regular
file, it is assumed to be a crashed leftover and deleted. It can just as well be a **live** transfer from another tab,
another MyXterm window, or (remote side) another person. After that, every later step addresses the temp file by path,
not by the handle that was written.

Local trace, default settings, two tabs on two different hosts both downloading `syslog`:
1. Tab A creates `~/Downloads/syslog.myxterm-part` (inode a) and writes.
2. Tab B gets `AlreadyExists`, sees a regular file, deletes it (`:1487`), creates its own (inode b).
3. A finishes: its byte count matches, `commit_local` hard-links the **path**, which is now inode b, to `syslog`.
4. A reports `TransferDone`, "size verified". The file holds host B's data, incomplete at that moment. B later fails
   with "appeared while downloading". If B is cancelled or fails, `syslog` stays truncated under a "done" row.

That is wrong-host content under a success message (priority 1). With checksums on, A fails instead, and then deletes
B's temp file in its error path (`:1790`), so B fails too. Still wrong, but not silent.

Remote side is the same shape: two uploads of the same name into one folder delete each other's temp file (`:1517`);
`sftp.metadata(part)` (`:1862`) and the checksum look at the other upload's file; the error path (`:1894`) removes a
file the transfer no longer owns. A legitimate file that happens to be called `x.myxterm-part` is deleted without a question.

**Fix.**
- Unique name per transfer: `.<name>.<96-bit random hex>.myxterm-part`, created with `create_new` / `CREATE|EXCLUDE`
  only. Never delete on collision; retry with a new random name.
- Stale temp files are cleaned up separately and explicitly (listed in the panel, removed on request or by age), never
  as a side effect of starting a transfer.
- Verify what was written, not what the path names now: local, open the temp file read+write and hash through the
  same handle, and compare `(dev, ino)` of the handle with `lstat(part)` immediately before the link/rename; remote,
  use `FSTAT` on the open handle for the size check instead of `STAT` by path.
- Only remove a temp file in the error path if this transfer created it (and, locally, the inode still matches).
- Tests: two engines, same name, same local dir, interleaved; same for two uploads into one remote dir; a pre-existing
  regular `name.myxterm-part` must survive.

### B2. "Open terminal here": `posix_quote` is not data-safe for every login shell; a directory name can run commands under fish
`crates/files/src/lib.rs:952-962` (`posix_quote`, `cd_and_shell`), `apps/desktop/src/connect.rs:109-135`.

`ssh host "cd '<quoted>' && exec \"$SHELL\" -l"` is parsed by the remote user's **login shell**, not by `/bin/sh`.
The quoting is correct for sh, bash, zsh, dash, ksh. The doc comment at `:950` already admits fish and csh "may read
some names differently". For fish it is worse than a misread: inside single quotes fish treats `\'` and `\\` as
escapes, so a backslash before the quote keeps the string open.

Directory name `x\';id;\'` (legal on any Unix file system) is quoted to `'/tmp/x\'\'';id;\'\'''`. Under fish's
quoting rules that tokenises as the string `/tmp/x''`, then `;id;` as a separate command. Any user who can create a
directory where the victim browses (`/tmp`, an upload area, a shared project folder) gets code execution as the victim
when the victim uses "Open terminal here" on or inside it, provided the victim's remote login shell is fish. Not
executed in this review; derived from fish's documented quoting rules. csh/tcsh fail differently (a newline inside
quotes is an error), which is a broken feature, not an injection.

This is exactly what CLAUDE.md §5 "structured args only, never shell-interpolate" exists to prevent. See Q&A below for
where a remote command is acceptable.

**Fix (in order of preference).**
1. Make the path bytes inert in every shell: send it in an alphabet no shell interprets and decode with a constant
   script, for example base64 of `<path>/.` (the `/.` keeps trailing newlines through `$(…)`), with a script that
   contains no `'` and no `\`:
   `exec sh -c 'cd -- "$(printf %s "$1" | base64 -d)" && exec "${SHELL:-/bin/sh}" -l' sh <base64>`.
   The whole command then consists of a constant plus `[A-Za-z0-9+/=]`.
2. Fast path: when the path matches `^/[A-Za-z0-9._/@%+=:,-]*$` no quoting is needed at all; use the encoded form
   only for the rest.
3. Until one of these ships, refuse "Open terminal here" for paths containing `\`, `'`, or control characters, with a
   message.

Also: require `dir` to be absolute and use `cd --` (today `cd '-'` or a relative path is accepted); `"$SHELL"` unset
gives `exec "" -l` and a dead pane, so use `${SHELL:-/bin/sh}`. Add a test matrix that runs the command through real
`sh`, `bash`, `zsh`, `fish`, `tcsh` in Docker with hostile names (`\`, `'`, `\'`, newline, `$(…)`, leading `-`).

### B3. Production safety is not implemented for Files (UI_SPEC §5 is a release gate)
`apps/desktop/src/files_panel.rs:1068-1083` (`apply_chmod`), `:2170-2260` (`delete_row`), `:2868-3020` (`conflict_card`), `:494-500`.

UI_SPEC §5: on a PROD pane "save/delete/overwrite/chmod confirms host+path" and the `PROD` tag appears in "every
confirmation". Today:
- **chmod has no confirmation at all.** Enter in the octal field applies it, on any environment.
- **Delete** confirms with host label and path, but the dialog is identical on PROD and lab: no `PROD` tag, no extra
  step. `environment` is only used for the header band (`:1698`, `:1720`).
- **Overwrite**: the conflict card names host and path, but carries no `PROD` tag, and "apply to all" turns one click
  into N overwrites on PROD.
- **Rename** on PROD is not confirmed (§5 does not list it; decide and record it).

**Fix.** One shared confirmation component for destructive remote operations that takes the environment: on PROD it
shows the `PROD` plate, host and full path, has no default button, and for recursive delete requires a deliberate
second action (type the folder name, or hold-to-confirm). chmod gets the same component (old mode → new mode). "Apply
to all" on PROD lists the files it will replace. Add these cases to the production-safety suite, since CLAUDE.md §5
makes that suite a release gate.

---

## Major

### M1. Overwrite and no-clobber are decided at the start of a transfer and enforced by nobody at the end
`crates/files/src/lib.rs:1657-1675`, `:1716-1740`, `:1821-1836`.

- **Lost update.** The conflict card shows the size and date of the existing file; the user approves replacing
  *that*. `posix_rename` at commit replaces whatever is there minutes later. A colleague's save in between is
  destroyed without notice. Fix: re-`lstat` the target immediately before commit; if size or mtime differ from what
  the user approved (or a target appeared where none was), stop and ask again.
- **No-clobber depends on the server.** For a free name the commit is plain `SSH_FXP_RENAME` (`:1665`) and the comment
  on `Commit::Rename` relies on OpenSSH refusing to overwrite. Servers built on other libraries implement
  `SSH_FXP_RENAME` as `rename(2)`, which overwrites silently. The exposure window is the whole transfer. Fix: commit
  free names with `hardlink@openssh.com` + remove when offered (`russh-sftp` exposes `hardlink`), which cannot
  clobber on any server; otherwise re-`lstat` right before the rename and report the commit as "not guaranteed
  no-clobber on this server".
- Same pattern in `Op::Rename` (`:1069-1074`): stat, then rename. Same fix.
- Local fallback without hard links (`:1637-1644`) is stat-then-rename; small window, note it in the `Commit` docs.

### M2. Replace fallback can lose the target and says the opposite
`crates/files/src/lib.rs:1677-1703`, `:1888-1896`.

- `:1698` ignores the result of the restore rename, then reports "the old file was kept". If the restore failed
  (connection dropped, permissions), the target does not exist and the message is false.
- The caller's error path (`:1894`) then deletes the temp file, so the new content is gone as well; the only copy of
  anything is `<target>.myxterm-old`, which the user was never told about.
- A connection loss between the two renames leaves the same state with no message at all, and nothing detects it later.
- `:1680-1687` deletes any existing regular `<target>.myxterm-old` without asking. After the previous bullet that file
  can be the only copy of the old data.

Fix: check the restore result and report the real state ("the old file is at X.myxterm-old; the upload is at Y");
never delete the temp file when the target is missing; use a unique aside name; when a listing contains a
`*.myxterm-old` whose base name is missing, show a restore action. Test each step failing (inject errors at rename 1,
rename 2, restore).

### M3. Replacing a file silently changes its mode and owner and severs symlinks
`crates/files/src/lib.rs:1511-1513`, `:1657-1675`, `:1821-1836`; local `:1477-1481`.

- The temp file is created with the server default mode (typically 0644 after umask). Replacing a 0600 secrets file or
  key leaves it world-readable; a 0755 script loses its execute bit. Owner/group become the uploader's.
- A target that is a symlink is detected with `lstat` and then replaced by a regular file. Configuration layouts that
  rely on links (`enabled/x → ../available/x`) are broken silently, and the conflict card shows the link's own size.
- Local: a downloaded 0600 file (a private key) is created 0644 in `~/Downloads`, including while it is in flight.

Fix: on overwrite, copy the old file's permission bits to the temp file (`FSETSTAT` on the handle) before the rename
and say so; warn in the card when owner would change; for a symlink target either resolve it (`realpath`) and replace
the file it points to, or say "this replaces the link itself" in the card. Create local temp files 0600 and apply
`remote_mode & 0o777 & !umask` at commit.

### M4. Recursive delete follows a directory that is swapped for a symlink, and its cap is not enforced while deleting
`crates/files/src/lib.rs:1104-1140`, `:1084-1097`.

`remove_tree` does `lstat(path)` → `read_dir(path)` → children. Between the two calls another user with write access
to the parent (a tree under `/tmp`, a shared upload area, a tree with other-owned subfolders) can replace `path` by a
symlink to a directory; `read_dir` follows it and the children of the **link target** are deleted. The doc comment
("never following the link") holds only without a concurrent adversary. SFTP v3 has no `openat`/`O_NOFOLLOW`, so this
cannot be closed completely.

Also: the 10 000 cap is applied by `count_tree` before the delete, not by `remove_tree`; a tree that grows in between
is deleted without bound.

Fix: before descending, `realpath(path)` must equal the expected canonical path (parent's canonical path + name),
re-checked after `read_dir`; refuse to descend into directories not owned by the login uid, or writable by others
without the sticky bit, unless the user confirms that specifically; pass a remaining-budget counter through
`remove_tree`. State the residual race in the docs rather than claiming "never".

### M5. The OSC 7 host check is a heuristic, and two of its rules are wrong
`crates/terminal/src/osc7.rs:87-98`, `apps/desktop/src/files_panel.rs:424-434`, `:481`, `:550-557`, `:894-913`.

Anything that prints bytes into the terminal can emit OSC 7: `cat` of a file, `tail -f` of a web log with
attacker-controlled fields, a nested `ssh`. The payload checks (length, UTF-8, no controls, no `..`) are good. The host
field does not authenticate anything; an attacker who can print usually knows the host name. With "Follow" on, such
output moves the panel to a folder of the attacker's choice on the bound host. Follow is off by default and a folder
change clears open confirmations (`:578-584`), which is the right instinct. Remaining problems:

- **IP-bound sessions match on the first octet.** `same_host("10", &["10.0.0.5"])` is true: `reported` has no dot, so
  the short-name rule compares `short("10.0.0.5") == "10"`. Any session saved by IPv4 address accepts a fixed,
  guessable host (`10`, `192`, `172`). Fix: skip the short-name rule when either side parses as an IP address; add the test.
- **Short-name matching defeats the nested-ssh guard** it exists for: bound `web01.prod.example`, nested ssh to
  `web01.dev.example` whose shell reports `web01` → "Here". Fix: once `Event::RemoteHost` has arrived, match only
  against that value (exact, or its own short/FQDN pair) and stop matching the user-typed alias in `target.host`.
- Follow can change the folder a moment before a drop or an upload dialog returns, so a new file lands in a folder the
  user did not choose. Fix: suspend follow while a drag is over the panel, while a dialog/field is open, and bind
  every upload to the folder shown when the gesture **started**.
- A followed navigation closes an open rename/chmod field (`:580-584`) without returning focus to the list: a
  background event changes focus state (CLAUDE.md §5 UI rules).
- Panel header text "it never follows a nested ssh" (`:1695`) overstates it. Say "follows only reports that name this
  host; a nested host with the same name can't be told apart".
- `parse_osc7` accepts Unicode format characters (RLO U+202E, isolates U+2066–2069, zero-width). They pass
  `is_control()` and can make the displayed path misleading. Reject or render them escaped.

### M6. Hot path: the measurement does not support the conclusion, and a report flood is unbounded
`benchmarks/results/2026-11-27-osc7-scanner/README.md`, `crates/terminal/src/osc7.rs:139-211`, `:351-377`,
`crates/terminal/src/pty_tap.rs:29-36`, `apps/desktop/src/terminal_view.rs:185-232`.

- "At least 10× faster than a PTY can deliver" cites no PTY or parser figure. The relevant comparison is the VT parser
  on the same input: at 1.65 GiB/s on colour-heavy output the scan is a second pass costing roughly 0.6 ns/byte on
  top of the parse. Whether that is 5 % or 20 % of the parse step is unknown, and the README says end-to-end was not
  measured. CLAUDE.md §4 asks for that number before merge. Mark the result "proposed" until TERM-002 gives it.
- The probe is an `#[ignore]` test on the `fast` profile at load average ~6, median of 3. It is not in the `benchmarks/`
  harness, not on the release profile, and no CI threshold watches it.
- Not measured: escape-dense worst case (`ESC [ m` repeated, 3-byte period), and long OSC/DCS bodies (OSC 8 links,
  OSC 52), where `Skip`/`Payload` advance one byte per `match`. Use `memchr3(0x07, 0x1b, 0x18)` plus a check for
  `0x1a` in those states, as the ground state already does.
- **Flood.** Each valid report allocates three times on the PTY thread (`percent_decode`, `path`, `host`) and is sent
  on an **unbounded** channel. Output that alternates two OSC 7 reports at PTY speed produces an unbounded queue of
  `Notice::Cwd`, one `CwdChanged` each, and with Follow on one SFTP `canonicalize` + `read_dir` each through another
  unbounded channel (`crates/files/src/lib.rs:486`). That breaks "bounded everything" and "zero allocations per parsed
  byte" under hostile output. Fix: keep the last emitted report in `TapReader` and drop repeats before parsing into
  owned strings; deliver through a latest-only slot (one `Mutex<Option<WorkingDir>>` plus the existing wake) instead
  of a queue; rate-limit followed navigations (trailing edge, ~100 ms).
- The zero-allocation claim is checked by a capacity assertion (`:325-334`), not by the counting-allocator test
  CLAUDE.md §4 names.

### M7. Conflict card and delete confirmation are mouse-only, and one unanswered question stalls the queue
`apps/desktop/src/files_panel.rs:2868-3020`, `:2170-2260`, `:1255-1256`; `crates/files/src/lib.rs:1549-1590`, `:848-878`.

- The conflict card's buttons have click handlers only. A keyboard user cannot answer it. "Enter never confirms" a
  delete is a sound default, but there is no other key path either, so delete cannot be completed from the keyboard.
  UI definition of done (keyboard + focus, a11y) is not met.
- Transfers run strictly one at a time, and `decide` waits without limit. One unanswered card blocks every transfer
  behind it, including ones with no conflict.

Fix: make both cards focus scopes with Tab order, visible focus rings, mnemonics, Escape = skip/cancel, and no default
button on PROD; move focus into the card only if the panel already has focus, otherwise mark the panel and tab as
"needs answer". Let conflict-free transfers overtake a waiting question, or park the waiting one at the end of the queue.

---

## Minor

1. **`unsafe` scope** (`crates/terminal/src/pty_tap.rs:11`, `crates/terminal/src/lib.rs:9-11`). The forwarding itself
   is sound (see Q&A). But `#![allow(unsafe_code)]` covers the whole module, and with crate-level `deny` any future
   module can opt out the same way. Put `#[expect(unsafe_code)]` on the one method, or better move `TapPty` into a
   ~100-line crate of its own so `myxterm-terminal` returns to `forbid(unsafe_code)`. Add a CI check that fails on
   `unsafe` outside that file.
2. **Coupling to alacritty internals.** The tap assumes `Pty::reader()` is the master `File` and that registration is
   on the original descriptor. Pin `alacritty_terminal = "=0.26.x"` (today `"0.26"`) and note in ADR-0002 that a bump
   needs a re-read of `tty/unix.rs` and `event_loop.rs`.
3. **Sink runs under the terminal lock.** `pty_read` reads again while holding the `Term` lock, so the sink can be
   called with it held. Today it only does a channel send. Say "must not lock the terminal" in the `TapPty::new`
   contract (`pty_tap.rs:44`), not only "cheap".
4. **Linux EOF/EIO path is unverified here.** The code is right by reading (the error is propagated before `feed`),
   but the only test is `lib.rs:761`. State "Linux: verified in CI run N" or "not verified".
5. **Scanner vs. VT parser.** The scanner is stricter than vte (it drops an OSC ended by `ESC` + other, and after a C0
   control inside `ESC`), never laxer. Safe; add one differential test against `vte` so it stays that way.
6. **`%2F`** decodes to a separator (`osc7.rs:42-56`). Harmless after normalisation; decide and document.
7. **chmod follows symlinks and offers setuid/setgid** (`crates/files/src/lib.rs:1076-1082`). `SETSTAT` on a link
   changes its target, and a file swapped for a link between listing and chmod exposes another file. `lstat` first and
   refuse links (or say "changes the target"); `FSETSTAT` on an opened handle after comparing `FSTAT` with the listing;
   make bits above `0o777` an explicit, separately confirmed choice.
8. **Checksum downgrade sticks for the session** (`:1429-1436`). Any non-hash output sets `exec_unavailable`: one
   unreadable file, or a `.bashrc` that prints a greeting. Later transfers are then "size verified" although the user
   asked for SHA-256. Distinguish "tool missing" (exit 127; probe once with `command -v`) from a per-file failure, and
   find the hash by scanning lines for 64 hex digits + two spaces. Same noise problem for `remote_hostname` (`:906-938`):
   a greeting line that looks like a host name is added to `bound_hosts`. Wrap both outputs in a fixed sentinel.
9. **Torn uploads verify as SHA-256 OK** (`:1843-1880`). The hash is of the bytes sent; a local file modified in place
   at the same size during the read is uploaded inconsistent and "verified". Re-check local size and mtime after the
   pump, as the download side does for the remote file.
10. **`let _ = dst.sync_all()`** (`:1851`) discards real `fsync` errors, not only "unsupported". Ignore only the
    unsupported case.
11. **mtime strictness** (`:1872-1877`): servers with coarse timestamps (2 s) fail every upload. Compare with tolerance
    or downgrade to a warning.
12. **`OpenFlags::TRUNCATE` with `EXCLUDE`** (`:1511`) is pointless on OpenSSH and dangerous on a server that ignores
    `EXCL` (a planted link at the temp name would be followed and truncated). Drop `TRUNCATE`; `lstat` the temp name
    after opening and require a regular, empty file. B1's random names remove most of this.
13. **`begin_delete` bumps `generation`** (`files_panel.rs:987-1008`) without issuing a listing. A listing in flight
    becomes stale and `loading` may never clear. Use a separate counter for count requests.
14. **`command_in_dir`** (`connect.rs:115-122`) only strips `-o X=…` in the two-argument form. `-oRemoteCommand=…`, a
    `RemoteCommand` in the user's ssh config, or `-N`/`-T` in saved options make the pane fail. Add
    `-o RemoteCommand=none` explicitly before `--`.
15. **Files that report size 0 but have content** (`/proc`, some device exports) fail with "size mismatch" (`:1753`).
    Not unsafe; give a clearer message.
16. **Windows / serial / telnet.** No OSC 7 on Windows (`LoopPty = tty::Pty`) and none for stream sessions. Acceptable
    because Files has no consumer there yet. Record both as "not supported" in `features.toml`, and note that Windows
    shells usually report with OSC 9;9, which this parser does not read.

---

## Answers to the questions asked

**Is the dup'd-fd reading correct?** Yes. `try_clone` gives a second descriptor on the same open file description, so
`O_NONBLOCK` is shared and the reader behaves exactly as alacritty's own. The poller stays registered on the original
descriptor, which lives in `self.pty` next to the duplicate, and readiness is a property of the description, so
level-triggered polling is unaffected. The duplicate is close-on-exec. `Ok(0)` (macOS) and `EIO` (Linux) are passed
through untouched, with the raw OS error intact for alacritty's `EIO` check. Ordering: the loop reads into
`buf[unprocessed..]`, so every byte reaches the scanner exactly once, in stream order, before it is parsed; a contended
terminal lock does not cause a rescan. The notice can reach the UI before the prompt is drawn, which is harmless. Drop
order (PTY first, duplicate a moment later) does not change hang-up timing in practice.

**Is the unsafe forwarding sound?** Yes. `register`'s contract is that the registered sources outlive the registration.
The sources are the wrapped `Pty`'s descriptors; `TapPty` owns the `Pty`; the duplicate is never registered. No
obligation is added or weakened.

**Is there a safer alternative?** Not inside alacritty 0.26. `EventLoop` is generic only over the PTY, the parser is
driven into `Term` directly, unknown OSCs end in a log call, and no `Event` carries them. So the choices are: (a) this
tap; (b) a second `vte::Parser` with your own `Perform`, same unsafe, slower; (c) your own PTY loop, as `stream.rs`
already has, which removes the `unsafe` and the alacritty coupling and is where ADR-0001 is heading anyway. Keep (a)
now, isolated as in Minor 1; take (c) with the engine replacement.

**Is the parser safe against hostile output?** Payload handling: yes (bounded buffer, strict decoding, no traversal,
no controls). Trust in the report: no, and it cannot be; see M5 for the two concrete matching bugs and M6 for the flood.

**Any path to silent data loss or overwrite?** Yes: B1 (wrong content committed, default settings), M1 (lost update;
clobber on servers whose rename overwrites), M2 (target missing with a message saying it was kept), M3 (mode change).

**Symlink attacks on the remote temp name?** A link planted at the name is refused on OpenSSH (`O_EXCL`), so it is a
denial of upload only. After creation, the by-path steps (`SETSTAT`, `STAT`, checksum, rename) can be redirected by
someone with write access to the folder. Random names (B1), handle-based checks, and Minor 12 close what SFTP v3 allows.

**Is a remote shell command acceptable under "structured args only"?** SSH has no argv for remote execution; a command
string for the login shell is the only interface. So the rule has to mean: the command string is a **constant**, and
untrusted data travels out of band or in an inert alphabet. `HASH_SCRIPT` (`:1368`, path on stdin) and `hostname`
meet that and are acceptable. `cd_and_shell` does not: it interpolates quoted data, and B2 shows the quoting is not
universal. Write the rule into an ADR in that form so the next remote command follows it.

## What blocks the release
B1, B2, B3. M1–M4 block calling XFER-002 / XFER-102 / SFTP-004 "done" in `features.toml`; M5 blocks enabling Follow by
default; M6 blocks any performance claim for TERM-011; M7 blocks the accessibility gate.
