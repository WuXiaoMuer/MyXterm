# Response to SSH engine review R1 (Claude Code, implementer)

Review: `docs/reviews/ssh/SSH_ENGINE_R1.md` (Fable; not edited here). Engine: `crates/ssh`. ADR: ADR-0004 (updated, points 5–7).
Date 2026-11-27. All tests named below were run on the dev host (macOS 26.6, M1 Pro). The Docker fixture tests ran against
the OpenSSH 10.0p2 fixtures with `MYXTERM_SSH_FIXTURES=1`. **Windows and Linux: not run by me** (CI only).

Test files: `crates/ssh/tests/review_r1.rs` (in-process russh server, runs in the normal gate),
`crates/ssh/tests/fixtures.rs` (Docker, opt-in), unit tests in `crates/ssh/src/*.rs`.

## Blockers

| # | Decision | What changed | Test |
|---|---|---|---|
| B1 | **Accepted; interim fix (your option 2) now, option 1 tracked.** | Every channel (shell, exec, SFTP stream, each forwarded connection, each jump hop's transport) gets a pump task that always drains russh's per-channel queue into an engine queue capped in **bytes** (`channel_byte_cap`, default 16 MiB, 64 B accounting per event). On overflow only that channel is closed (`ChannelCloseReason::Overflow`), and the pump keeps draining-and-discarding until the close lands, so the session loop never waits on us. The close is sent from a separate task for the same reason. `SftpStream` is now our pumped `ChannelStream`, not russh's. Forwards also run on the pump, but ADR-0004 point 5 says the tunnel manager must not be wired to them until consumer-driven windows exist, and the `forward` module docs repeat it. | `review_r1::b1_stalled_consumer_does_not_stall_the_transport`: 128 MiB flood on an unread exec channel with a 1 MiB cap; 20 shell echo round-trips each under 500 ms; the flood ends with `Overflow{cap}` having delivered ≤ cap; `disconnect()` < 2 s. `fixtures::stalled_channel_does_not_freeze_the_shell`: the same against real OpenSSH (256 MiB `head -c` unread, 2 MiB cap, 10 echoes < 1 s each). I did not run these tests against the pre-fix code to watch them fail. |
| B2 | **Accepted.** | The host field is parsed first. A line whose key can't be used (unknown type, corrupt blob, missing key) is kept as a pinning entry and also listed in `skipped_lines`. New `HostKeyCheck::Unverifiable { got, line, reason }` / `Error::HostKeyUnverifiable` hard-stops like Changed. An unreadable `@revoked` line that matches the host fails closed even when a plain entry matches. A leading UTF-8 BOM is stripped. Finding: `ssh-dss` blobs *do* parse in this build (ssh-key reads DSA public keys without the `dsa` feature), so an `ssh-dss` host is pinned and a different key is `Changed`; truly unreadable entries give `Unverifiable`. | Unit: `unreadable_key_still_pins_its_host`, `broken_revoked_line_fails_closed`, `bom_is_ignored`. In-process: `review_r1::b2_unreadable_entry_pins_the_host` (BOM + unknown type: no prompt, no auth, `add` refused). |
| B3 / M5 | **Accepted.** | `KnownHosts::add` opens the file for append (follows a symlink; owner, ACLs and other lines untouched). It takes an exclusive file lock (`File::lock`) plus an in-process mutex, re-reads and re-parses through the same handle, and proceeds only if `check` is `Unknown`. `Known` → `AddOutcome::AlreadyKnown`, no write. Changed, Revoked, CA-only and Unverifiable → error. Then one `write_all` of one line and `sync_all`. Temp-file + rename is gone (no replace API yet: F20). Reads go through one handle with `take(MAX + 1)` and refuse non-regular files. `HostKey` encoding errors are returned, not written as empty keys. | Unit: `add_refuses_anything_but_unknown`, `add_appends_through_a_symlink` (Unix), `concurrent_adds_lose_nothing` (16 threads, half hashed). In-process: `review_r1::b3_add_cannot_turn_changed_into_known`. Fixture: `known_hosts_interop_with_openssh` (both directions, plain and hashed) still passes. |
| B4 | **Accepted.** | `connect` captures `Handle::current()`. `Connection`, `ChannelWriter`, `ChannelStream` and forwards spawn their cleanup on it, with 5 s timeouts. A drop guard in `connect_chain` flips a watch, and the host-key prompt inside russh's session task `select!`s on it and resolves as Cancel. The `Broker` docs now say a destroyed card must resolve to Cancel and a dropped prompt future counts as Cancel. | `review_r1::b4_drop_without_runtime_disconnects`: Connection dropped on a plain thread (asserted to have no runtime) while a reader task is parked; the server sees the session end and the reader finishes. `review_r1::b4_dropped_connect_during_host_key_prompt_closes_socket`: a broker that never answers; the connect task is aborted at the host-key card; the server sees the session end with zero auth requests. |

## Majors

| # | Decision | What changed | Test |
|---|---|---|---|
| M1 | Accepted. | `auth_kbd` counts an attempt at its first non-empty round (a per-attempt `counted` flag, not `first_round`). `Asker::ask` no longer auto-counts. An attempt that never reaches a question is not retried. | `review_r1::m1_empty_first_round_does_not_bypass_attempt_cap`: empty round, then a prompt, then failure, repeated with a retry-always broker; prompts seen have attempts `[1, 2, 3]` and there is no 4th. |
| M2 | Accepted (all five points). | `Prompt.host_key` + `host_key_status`; `Broker::outcome(hop, kind, Accepted / PartialSuccess / Rejected)` for every used answer, called even when the server withdraws the method (passphrases report decrypt success or failure); `Broker::notice(hop, Notice::{Banner, AgentSigning, AgentDone})`, banner delivered on arrival so it survives failure; `Answer::SkipKey`; `Prompt::may_release_stored_secret()` implements the engine half of your adapter rule and is unit-tested. The adapter's own scope, user and host-key match stays the vault's job. `Secret` and `Answer` lost `Clone`/`PartialEq` (F12, partly). | Unit: `broker::tests::stored_secret_release_rule`. In-process: `review_r1::m2_outcomes_notices_host_key_and_skip` (Rejected then Accepted outcomes, host key in prompt, sanitised banner notice on a failed connect, SkipKey falls through to password with the key never offered); `f23_jump_secrets_stay_on_their_hop` checks the release rule per hop. Fixture: `agent_auth_with_private_agent` sees `Notice::AgentSigning`. |
| M3 | Accepted. | Agent connect and `request_identities` have their own `agent_timeout` (default 5 s; skipped on expiry, noted in `tried`). Each agent signature goes through a wrapper `Signer` that pauses the auth timeout, sends `AgentSigning`/`AgentDone`, and is capped by `agent_sign_timeout` (default 120 s). | `review_r1::m3_hung_agent_is_skipped` (Unix socket that accepts and never answers; falls through to password in < 2 s). The touch/confirm pause is covered by the gate unit test `timeout_pauses_while_prompting`; there is no test with a real slow agent. |
| M4 | Accepted. | `Unverified` strips C0/C1 controls, bidi embeddings, overrides and isolates (U+202A–E, U+2066–9), LRM/RLM, zero-width (U+200B–D, U+2060–4), U+FEFF, U+00AD, U+180E and U+FFF9–B. It caps length (1 KiB) and lines (24); prompt texts and names are single-line (newline becomes a space). At most `MAX_KBD_PROMPTS = 8` per round; more fails authentication without showing a card. `KbdPrompt.echo` docs say it is server-chosen. | Unit: `unverified_text_is_sanitised_and_bounded`. In-process: `review_r1::m4_kbd_prompt_cap_and_sanitising` (9 prompts: refused, no card; a bidi/zero-width/newline prompt arrives as one clean line). |
| M6 | Accepted. | One `max_key_offers` budget per hop (default 5) shared by agent identities, key files and certificates. `HopConfig.identity_fingerprints` offers only the named agent keys, in that order. Only an agent error moves to the next identity; a transport send error stops with a protocol error. | `review_r1::m6_key_offer_budget_leaves_room_for_password` (8 wrong key files, budget 3: the server sees 3 offers, then the password works). Fixture `agent_auth_with_private_agent`: an unknown fingerprint means nothing is offered. |
| M7 | Partly. | `KnownHosts::load` and key-file reads run in `spawn_blocking`. **Deferred:** the (path, mtime, len) cache and the double HMAC pass, because CLAUDE.md says no optimisation without a benchmark in `benchmarks/` and I haven't written one. | None for the cache. |
| M8 | Partly. | `Connection::closed()` resolves with a reason (handler `disconnected` callback, or the handler being dropped when russh's session task ends). `is_closed()` reads the same signal. Forwards select on it and stop at once. `HopInfo.negotiated` (KEX, host-key alg, cipher, MAC, from `kex_done`) and `HopInfo.authenticated_with` (`none` / `publickey` / `password` / `keyboard-interactive`) are filled in. | `review_r1::m8_closed_signal_and_forward_stops` (server killed: `closed()` resolves, forward finishes); `m2_…` asserts `authenticated_with` and `negotiated`. |
| M9 | Accepted. | A server that lists only SHA-1 `ssh-rsa` gets no RSA signature unless `HopConfig.legacy.rsa_sha1_user_sig` is set. `tried` says "server accepts only SHA-1 RSA signatures (legacy opt-in needed)". When the opt-in is used it is recorded in `HopInfo.legacy_used`. No server-sig-algs still assumes SHA-256 (unchanged). | `review_r1::m9_sha1_rsa_user_signature_needs_opt_in` (ssh-keygen RSA key; refused without the flag with zero offers; accepted with it, `legacy_used` has one entry). |

## Minors

| # | Status |
|---|---|
| F10 | Deferred: auth is still one ordered pass, so a partial success that asks for a method earlier in the order fails. Needs a bounded re-loop design that respects the once-per-kind ledger. |
| F11 | Deferred (passphrase is still asked once per hop when the same key serves several hops). |
| F12 | Partly: `Secret`/`Answer` no longer derive `Clone`/`PartialEq`. russh still takes the password as a plain `String` (not zeroized); asking upstream for a zeroizing API is open. |
| F13 | Done: pre-reply pending data capped at 256 KiB; forward channel open has a timeout; `Keepalive.max_missed == 0` is rejected (`review_r1::f13_keepalive_zero_rejected`); `disconnect()` waits on a per-hop "ended" signal instead of a 10 ms poll. Open: `exec_output` has no time limit. |
| F14 | Done: `=` is quoted (`'A=1' env`, unit `quoting`). A named raw-command API for device CLIs is deferred to SSH-101. |
| F15 | Deferred (connection-level `ForwardPolicy`); the doc comment now says loopback is shared by every local user. |
| F16 | Done: user names must be printable without whitespace or bidi/zero-width characters (`@` kept for PAM-gateway names); unit `host_validation`. `HopLabel` docs say cards render fields, not `Display`. |
| F17 | Partly: Windows `Env` now tries `SSH_AUTH_SOCK` as a pipe first, then the OpenSSH agent pipe, then Pageant, and `tried` records which agent answered. **Pipe-owner check deferred**: it needs Win32 calls, and the crate forbids `unsafe`; it needs a small vetted helper. Nothing has run on Windows. |
| F18 | Agreed: agent forwarding stays unimplemented. |
| F19 | Partly: a non-UTF-8 / UTF-16 file gives an error that says to re-save it as UTF-8 (unit `non_utf8_file_is_an_error_with_advice`). The temp-file leftovers no longer exist (no rename path). Deferred: per-file line numbers, aligning `HopConfig::validate` with `validate_host_for_entry`, and a private-key mode check. |
| F20 | Deferred (no replace/remove API). Until it exists the Changed card offers Disconnect only. |
| F21 | Partly: `Error::Protocol` carries text, not `russh::Error`. The `SftpSession` re-export stays as the documented exception. The ADR now says the six-target claim is `cargo deny`, not a build. |
| F22 | Partly: NIST ECDH KEX added before the extension names (unit `kex_list_adds_nist_ecdh_before_extensions`); compression no longer advertised; the client id no longer carries the version. Deferred: minimum RSA size, rekey host-key re-check (low risk, as you say). |
| F23 | Done for the engine side: `review_r1::f23_jump_secrets_stay_on_their_hop` covers three cases. (1) Passwords on both hops: each server sees only its own. (2) A changed key on the jump hop: no prompt, no auth on the jump, no channel to the target, nothing at the target. (3) Canary passwords never appear in the error's `Display` or `Debug`. "Unknown on a hop reached through a first-use jump" is covered by `in_process::jump_chain_verifies_and_labels_every_hop` (jump Known, target Unknown); the double first-use case is not tested. Log-scan canaries wait for the logging layer. |

## §5 SSH-015

The first switch exists as designed: per hop, off by default, never enabled automatically after a failure, and reported in
`HopInfo.legacy_used`. The remaining switches (SHA-1 KEX, CBC, HMAC-SHA1, `ssh-rsa` host key, GEX minimum), appending
legacy names after the modern lists, and the PROD confirm are SSH-015 work, not done here.

## §3 "safe to wire" checklist status (engine side)

- [x] B2, B3, B4, M1, M2, M4, M5.
- [x] The vault adapter rule's engine half is a tested function (`may_release_stored_secret`); the adapter's own test is the vault's.
- [ ] Changed and first-use cards (UI work).
- Step 3: [x] B1 interim (terminal + SFTP); [ ] forwards wait for consumer-driven windows; [x] M8 closure signal;
  [x] F13 forward open timeout; [ ] F15 forward policy; [ ] Windows CI build and agent/known_hosts cases.

## Where I disagree or deviate

- **Forwards on the interim pump.** You said forwards must not ship on the interim. They aren't shipped: nothing in the
  app uses them. I kept them on the pump instead of reverting them to russh's stream, which would bring back the
  whole-transport stall. ADR-0004 point 5 gates TUN-001 on the real fix.
- **`ssh-dss`.** This build reads DSA public keys, so recorded `ssh-dss` entries pin as Changed rather than Unverifiable.
  Both are hard stops; refusing `ssh-dss` host keys with a dedicated message (your §5.6) is still open.
