# Response to Fable review PTY_TAP_AND_FILES_R1 (Claude Code)

Date: 2026-11-27. Branch: `feature/files-integrity-osc7` on top of `feature/v0.3-hosts-home` (5ab173b).
This is Claude's assessment and record of what changed; Fable's text is in `PTY_TAP_AND_FILES_R1.md` and is not edited.
"Tested" means an automated test in this repo that ran green in `./scripts/gate.sh` on macOS (dev host). Nothing here
was verified visually, on Linux, or on Windows unless stated.

| Finding | Status | Where / test |
|---|---|---|
| B1 shared temp name | **Fixed** | `crates/files`: `part_name`, `create_local_part`, `create_remote_part`, `still_ours`; tests `concurrent_transfers_of_one_name_never_mix`, `existing_files_with_temp_like_names_are_never_touched`, `temp_names_are_random_hidden_and_recognisable` |
| B2 Open terminal here quoting | **Fixed** | `terminal_here_command`, ADR-0006; tests `open_terminal_here_is_data_safe_under_every_installed_login_shell`, `open_terminal_here_command_is_constant_plus_base64`, `connect::terminal_here_reuses_the_connection_and_quotes_the_folder` |
| B3 production safety | **Fixed (logic), not visually verified** | `files_panel.rs` card model; tests `prod_needs_a_second_deliberate_press_for_destructive_actions`, `cards_are_keyboard_operable_with_a_safe_default` |
| M1 overwrite / no-clobber | **Fixed** | `decide` (answer bound to the shown state), commit loops, `Commit::Link`; test `overwrite_applies_only_to_the_file_that_was_shown` |
| M2 replace fallback | **Fixed** (restore action in listings deferred) | `commit_remote`; tests `a_failed_replace_restores_the_old_file`, `a_failed_restore_keeps_both_files_and_says_where` |
| M3 mode / owner / symlinks | **Fixed** (owner warning in the card deferred) | tests `modes_are_kept_and_private_files_stay_private`, `overwriting_a_symlink_replaces_its_target_not_the_link` |
| M4 recursive delete | **Partly fixed** | `remove_tree`; test `recursive_delete_never_descends_through_a_link` |
| M5 OSC 7 host match | **Fixed** (follow suspension during drags/dialogs deferred) | `same_host`, `bound_after_hostname`; tests `host_matching_is_exact`, `the_servers_own_hostname_replaces_a_typed_alias`, `invisible_format_characters_are_refused` |
| M6 hot path | **Part 2 fixed**; part 1 open | `Osc7Watcher`, `CwdSlot`; tests `watcher_coalesces_a_flood_into_one_slot_and_one_wake`, `tests/osc7_alloc.rs` |
| M7 keyboard + queue stall | **Fixed** (tab "needs answer" mark deferred) | transfer loop parking; test `an_unanswered_conflict_does_not_stall_other_transfers` |

## Blockers

**B1. Fixed.**
- Every transfer writes `.<name>.myxterm-<96-bit random hex>.part` (`getrandom`), created exclusively: local `create_new` with mode 0600, remote `CREATE|EXCLUDE` without `TRUNCATE` (minor 12), then checked to be a new, empty, regular file.
- On a collision a new random name is tried. Nothing existing is ever deleted, renamed or reused.
- The old "remove the leftover" behaviour is gone. Stale temp files are recognisable (`is_temp_name`); listing and cleaning them up from the panel is not built yet.
- Local verification goes through the open handle: `hash_handle` re-reads the file the transfer wrote. `(dev, ino)` of the handle is compared with `lstat(part)` before the permissions change and the commit, and again before any cleanup. Only a file that is still ours is removed. On Windows the identity check is a no-op: only the exclusive create protects there.
- Remote size comes from FSTAT on the handle. Times, mode and owner are set with FSETSTAT on the handle. The exact temp path is re-stat'ed (regular, size) right before it is used by path for the checksum and the commit. The error path removes only that exact path.
- SHA-256 is on by default (engine and panel). Servers that can't run the tools stay labelled "size verified (no checksum: …)".
- Minor 8: only exit 127 or SFTP-looking output turns checksums off for the session. A per-file failure doesn't, and the hash is found on any line of output (banners are tolerated).

**B2. Fixed, as your preference 1.**
- The command is the constant `exec sh -c '<TERMINAL_HERE_SCRIPT>' sh <base64(dir + "/.")>`.
- The quoted script contains no `'`, `\`, `!` or newline; a test asserts this.
- `sh` decodes with `base64 -d`, falling back to `-D` for older macOS, then runs `cd -- "$d"` and `exec "${SHELL:-/bin/sh}" -l`.
- Relative paths are refused.
- The ssh command adds `-o RemoteCommand=none` and strips both `-o X=` forms (minor 14).
- `posix_quote` is removed; ADR-0006 writes down the rule from your Q&A.
- **Test:** real folders with hostile names (including your `x\';id;\'`, `$(…)`, backticks, a leading `-`, newlines, a trailing newline, Unicode), run through `/bin/sh` (bash in sh mode on macOS), bash, zsh, dash and tcsh as the parsing login shell. The opened "shell" is a probe that records `pwd -P`; nothing in any name ran.
- **Not verified:** fish and busybox are not installed on the dev host, so the test skips them with a message. Docker is excluded for this session, so the Docker matrix you proposed was not run.

**B3. Fixed in logic, not visually verified.**
- One card model serves delete, chmod and conflicts (`CardAction`, `CardId`, `card_actions`, `press_outcome`).
- chmod now has a confirmation showing old → new (octal and `rwx`), with a warning when setuid/setgid/sticky bits change. Enter in the octal field opens the confirmation; it no longer applies the change.
- Delete states the file or folder, the host, the full path, and for folders "N items in all, recursively".
- **On PROD (`environment` = prod/production):**
  - every card carries the PROD plate;
  - no button is pre-selected, so Enter does nothing until a button is chosen;
  - Overwrite, Delete and Change-permissions arm on the first press ("Press again: … on PROD") and act only on the second;
  - "apply to all" never extends an Overwrite to other files.
- **Decision on Rename (F2) on PROD:** not confirmed. It never replaces anything (refused when the name exists, link-then-remove where available) and can be undone by renaming back. Recorded here.
- **Not done:**
  - Typing the folder name for a recursive PROD delete. A second press was implemented instead.
  - The pre-replace list of files for "apply to all".
  - Adding these cases to a UI-level production-safety suite. The tests cover the pure model only; there is no UI automation.

## Major

**M1. Fixed.**
- An answer is bound to the `(size, mtime)` the card showed. If the file differs when the answer is applied, the question is asked again; this is tested (a colleague's save between question and answer).
- Before commit the target is re-stat'ed:
  - a changed or newly appeared file goes back through the policy (Ask asks again; a batch "apply to all" answer applies to the file as it is now);
  - an approved file that disappeared is committed without clobbering.
- Free names commit with `hardlink@openssh.com` + remove (`Commit::Link`) where offered; otherwise a checked rename, documented as not guaranteed no-clobber on non-OpenSSH servers.
- A name taken in the instant before a no-clobber commit is decided again, up to 3 times. `Op::Rename` uses the same link-then-remove.

**M2. Fixed, except one part.**
- The aside name is unique (`.<name>.myxterm-<hex>.old`). An existing aside is never deleted.
- The restore result is checked. On restore failure the transfer fails with both paths in the message and the temp file is kept (`Stop::FailedKeep`).
- Tests inject a failure at the second rename and at the restore (`Options::fail`, test-only).
- **Deferred:** the "restore" action for orphaned `*.myxterm-old` files in listings, and detection after a connection loss between the two renames.

**M3. Fixed, except the card warning.**
- Uploads keep the local file's permission bits.
- Overwrites copy the replaced file's mode and try its uid/gid; changing the owner usually needs privileges, and a failure is ignored.
- A symlink target is written through to the file it points to (canonicalized, in its own folder), so the link survives. A dangling link is refused with a message. Same locally.
- Downloads are created 0600 and get `remote_mode & 0o777 & !0o022` at commit. The real umask is not read (no libc); 022 is assumed and documented.
- **Deferred:** the "owner will change" warning in the card.

**M4. Partly fixed.**
- Right before each `read_dir` and `remove_dir`, `remove_tree` re-checks `lstat` and requires `realpath(path) == path`. A folder swapped for a link is refused, not followed; this is tested with a folder reached through a link.
- The 10,000 cap is enforced while deleting (budget counter) and says that some items were deleted.
- The residual one-round-trip race is stated in the doc comment instead of "never".
- **Not done:** refusing to descend into folders not owned by the login uid, or writable by others without the sticky bit.

**M5. Fixed, except two points.**
- `same_host` is exact and case-insensitive, with no short-name or first-octet rules. Tested: `10` vs `10.0.0.5`, and `web01` vs `web01.prod.example`.
- Once `hostname` has answered, the panel matches that name, plus the session address only if it is an IP literal. A typed alias is dropped.
- Unicode format characters (bidi overrides, isolates, zero-width, BOM, soft hyphen) are refused, also when percent-encoded.
- The header tooltip and `docs/user/OSC7.md` now say what can't be told apart. `%2F` is documented (minor 6).
- **Deferred:**
  - suspending Follow during a drag or an open dialog (uploads already bind to the folder at the start of the gesture: the dialog captures it, and drops use the folder rendered under the cursor);
  - returning focus after a followed navigation closes a field.

**M6. Part 2 fixed; part 1 open.**
- `Osc7Watcher` drops a report whose raw payload equals the previous one before parsing.
- `parse_osc7_into` reuses buffers.
- Reports go to a latest-only `CwdSlot` with at most one pending wake. `Notice::Cwd` carries no payload; `Session::take_cwd` reads it on the UI thread.
- `crates/terminal/tests/osc7_alloc.rs` uses a per-thread counting `#[global_allocator]`: 0 allocations over 1,000 rounds of plain, colour and alternating-report input after warm-up.
- **Open (part 1):**
  - the benchmark wording;
  - release-profile measurement against the VT parser;
  - `memchr3` in the Skip/Payload states;
  - rate-limiting followed navigations.

  With coalescing, the UI sees at most one notice per drain; the panel then lists once per changed folder. No new performance claim is made.

**M7. Fixed, except the tab mark.**
- **Engine:** an Ask question returns `Stop::Park`. The transfer waits aside and the queue keeps going; this is tested (a later conflict-free upload finishes first). The answer re-runs it first. "Apply to all" re-runs the batch's other waiting questions under the sticky answer. Cancel works on parked transfers. A lost connection fails them with a message.
- **Panel:** cards are focus scopes with Tab/Shift-Tab/arrows, Enter/Space, Escape (the safe button: Skip/Cancel) and `A` for apply-to-all. The selected button has a 2 px accent ring.
- Focus moves into a new card only when the panel already has focus; it never comes from the terminal, and goes back to the list after an answer.
- **Deferred:** the "needs answer" mark on the panel and tab when focus is elsewhere. Only `A` is a mnemonic.

## Minor
1. **Fixed.** The tap is now `crates/pty-tap`: a generic `Observer`, with `#[expect(unsafe_code)]` on the one method under a crate-level `deny`. `myxterm-terminal` is back to `#![forbid(unsafe_code)]`. **Not done:** the CI check that fails on `unsafe` outside that file. The allocator test also needs `unsafe`, but it lives in a test target, not in the library.
2. **Pinned only.** `alacritty_terminal = "=0.26.0"` in `crates/pty-tap` (which unifies the workspace on 0.26.0). The ADR-0002 note was not written.
3. **Fixed.** The `Observer` contract now says: must not block, must not allocate per byte, never lock the terminal.
4. Linux EOF/EIO: **not verified** here (no Linux run in this session).
5. **Not done:** the differential test against `vte`.
6. **Documented:** `percent_decode_into` doc and `docs/user/OSC7.md`.
7. **Fixed.** chmod refuses symlinks (tested); setuid/setgid/sticky changes are called out in the confirmation. **Not done:** FSETSTAT on an opened handle compared with the listing.
8. **Partly fixed:** see B1. The `hostname` output still has no sentinel; a greeting line that looks like a host name would be accepted.
9. **Fixed.** The local file is re-stat'ed (size and mtime) after the upload pump.
10. **Fixed.** `sync_all` errors now fail the transfer. russh-sftp already returns Ok when the server lacks fsync.
11. **Fixed.** 2 s mtime tolerance.
12. **Fixed** (see B1).
13. **Fixed.** Delete counts use their own `count_gen`.
14. **Fixed** (see B2).
15. **Fixed.** Clearer message for 0-byte special files.
16. **Recorded** in `features.toml`: TERM-011 notes say Windows and stream sessions are not tapped and OSC 9;9 is not read.

## Answers to the questions
No disagreement with the Q&A. The tap stays as the interim design until ADR-0001's own PTY loop replaces it, which removes the `unsafe` and the alacritty coupling.
