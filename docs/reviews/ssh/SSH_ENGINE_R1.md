# SSH engine review R1 (`crates/ssh`, ADR-0004)

Reviewer: Fable (independent). Date: 2026-11-27. Gate: CLAUDE.md §6 "SSH" and "threat model".
Scope: `crates/ssh/src/*.rs`, `crates/ssh/tests/*`, ADR-0004, `crates/vault/src/askpass.rs` (header and rules),
UI_SPEC auth/host-key/production-safety rules, and my own DES-005 broker rules (`VAULT_SESSION_EDITOR_R1.md`).

**Verdict.** The policy core is sound: every hop is verified before any credential leaves, Changed / `@revoked` /
CA-only are hard stops, secrets come only from the broker and are bound to a hop by construction. I found no path that
sends a secret to the wrong hop. It is **not ready to wire in as it stands**: 4 blockers and 9 majors below. Most are
small changes; one (B1) is architectural.

## 0. How I checked, and what I did not check

- Read-only review. **Nothing was compiled and no test was run** (owner's constraint). Every statement about test
  coverage is from reading the test source, not from a run.
- russh behaviour was read from the registry copy `russh-0.65.4` (the version `Cargo.toml` pins). Statements marked
  **[russh]** come from that source: `src/client/mod.rs`, `src/client/encrypted.rs`, `src/client/kex.rs`,
  `src/negotiation.rs`, `src/session.rs`. I did not check `Cargo.lock` to confirm the resolved version.
- **Windows: nothing verified.** All Windows points are from reading code and from memory of Win32 behaviour; each is
  marked **[verify]**.
- OpenSSH behaviour is from memory and marked **[verify]** where a finding depends on it.

## 1. Answers to the review questions, in short

| # | Question | Answer |
|---|---|---|
| 1 | Anything sent before verification? | Only non-secret protocol data: the client id string, KEXINIT, the KEX public value, and (through a jump) the next hop's host and port in `direct-tcpip`. The user name (`authenticate_none`, `client.rs:591`) goes out after the key is accepted. **[russh]** verifies the KEX signature before it calls `check_server_key` (`kex.rs:405`, `mod.rs:2069-2077`), so the fingerprint on the card is one the peer proved it holds. |
| 1 | Changed / Revoked / CA-only refused for every hop? | Yes, the same `ClientHandler` serves every hop (`client.rs:151-230`). Fail-closed on a poisoned mutex too. Two holes around it: B2 (pinned host shown as first use) and B3 (`add` turns Changed into Known). |
| 1 | Several key types, ordering | Recorded types are offered first (`client.rs:257`), and any differing recorded key of any type is Changed (`known_hosts.rs:347-359`). This is stricter than OpenSSH and I agree with it. It needs a replace flow (F20) or users will edit the file by hand. |
| 1 | `KnownHosts::add` safe? | Injection and wildcard refusal: yes. Atomicity: yes for one writer. Not safe against: an existing different key (B3), symlinks (M5), concurrent writers (M5). |
| 1 | Hashed entries interop | Format and lookup name look right (`|1|salt|HMAC-SHA1(name)`, `[host]:port` for non-22, lower-cased). A fixture test exists (`fixtures.rs:415`); I did not run it. |
| 2 | Once per kind per hop, no re-send, Cancel sends nothing, answers bound to hop | Enforced structurally (one `Asker` and one russh handle per hop). One ledger bug (M1). "Cancel sends nothing" is true for secrets; public-key offers and the user name have already gone out by then, which the docs should say. |
| 2 | Can a jump or target redirect an answer? | No. The label comes from the config, never from the peer; the answer is passed to that hop's handle only. A hostile jump can point the next hop anywhere, and then only the host-key check protects: Known is safe, Unknown sets `host_key_first_use` (correct). |
| 2 | Keyboard-interactive text unverified everywhere? | Wrapped everywhere, banner included. The sanitising is too weak (M4). |
| 3 | Bounds and cleanup | Queues are bounded, but the bound is implemented as head-of-line blocking of the whole transport (B1). Cleanup depends on an ambient tokio runtime (B4). |
| 4 | Agent | Unix path fine. Windows has three open points (F17). Keep agent forwarding unimplemented (F18). |
| 5 | Local forwards | Loopback default is correct and tested. The escape hatch is a bare bool (F15). |
| 6 | Algorithms | Defaults are modern only. One silent SHA-1 path remains (M9). Design for SSH-015 in §5. |
| 7, 8 | Gaps, Windows | §3 checklist and F17/F21. |

## 2. Findings

### Blockers

**B1. One slow channel consumer stalls the whole connection. (blocker for step 3; major for a terminal-only wiring)**
`channel.rs:3-4` promises that a full queue makes "the transport stop reading". That is exactly the problem.
**[russh]** the session loop re-opens the peer's window as soon as data arrives (`session.rs:321-352`), then does
`chan.send(ChannelMsg::Data).await` on the bounded per-channel queue (`encrypted.rs:629`). When one reader does not
drain (a forwarded connection whose local client stopped reading, an SFTP download waiting on a slow disk, an `Exec`
held but not polled, a `Shell` reader whose task is busy), the loop blocks. Then nothing else on that transport moves:
other channels, keepalive handling, and `Msg::Disconnect` from `Connection::disconnect` (`connection.rs:165-176`, which
then just waits out its 15 s). Through a jump chain the stall also freezes every hop behind it.
This breaks "SFTP failure never blocks its SSH terminal" and the latency budget the moment Files and tunnels share the
terminal's transport, which is step 3.
Fix, in order of preference:
1. Consumer-driven flow control in russh: send `WINDOW_ADJUST` when the consumer takes data, deliver with `try_send`,
   treat data beyond the window as a protocol error. Propose upstream; carry a pinned patch meanwhile (record in the ADR).
2. Interim in the engine, acceptable for terminal + SFTP only: one pump task per channel that always drains russh's
   queue into an engine queue with a **byte** cap. SFTP inbound is bounded by the client's outstanding requests, so a
   cap of a few MiB is never reached by an honest server; on overflow close that channel, never the transport.
   Forwards must not ship on the interim (their inbound volume is peer-driven).
Add a release-gate test: with a forward or SFTP read deliberately stalled, a shell echo round-trip on the same
connection stays under the latency budget and `disconnect()` returns promptly.

**B2. A pinned host can be presented as "first use". (blocker)**
`known_hosts.rs:263-266, 284-287`: a line whose key cannot be parsed is dropped entirely, host field included. Then
`check` returns `Unknown` (`known_hosts.rs:363`) and the user gets a first-use card for a host that has a recorded key.
Cases that exist in this user base:
- a host recorded only with a key type this build cannot parse (`ssh-dss` on old network gear; the `dsa` feature is off);
- a UTF-8 BOM on line 1 (Notepad on Windows): `trim()` does not remove U+FEFF, so the first entry's host never matches
  (`known_hosts.rs:259`);
- an unparseable `@revoked` line: the revocation silently disappears.
A hard stop becomes a question, which is what `known_hosts.rs:347-349` says must not happen.
Fix: parse the host field first and keep the entry with `key: Unusable(reason)`. In `check`, if a matching plain or
`@revoked` entry is unusable and no usable plain entry equals the presented key, return a new
`HostKeyCheck::Unverifiable { line, reason }` and refuse, as for CA-only. Strip a leading BOM. Tests for all three.

**B3. `KnownHosts::add` is an unguarded way around the Changed hard stop. (blocker for the host-key cards)**
`known_hosts.rs:386-412` appends without looking at what is recorded. Appending a second key for a host makes the next
`check` return `Known` (`known_hosts.rs:344`). The only thing between a UI bug and "changed key accepted" is caller
discipline; ADR-0004 point 3 says policy lives in the engine.
Fix: inside `add`, parse the content it just read and require `check(host, port, key) == Unknown`. `Known` is a no-op
(also removes duplicate lines); Changed, Revoked, CA-only and Unverifiable return an error. Replacing a key is a
different, explicit API (F20). Also `known_hosts.rs:58`: `to_openssh().unwrap_or_default()` would write a line without
a key on an encoding failure; return the error instead.

**B4. Cleanup depends on a tokio runtime being current at drop; cancelled connects can leak. (blocker for wiring)**
- `connection.rs:187` and `channel.rs:139` use `Handle::try_current()`. The app drops tabs on the GPUI thread, where no
  tokio runtime is current. Then no DISCONNECT and no channel close is sent. The session task ends only when every
  sender clone is gone, and a reader task parked in `recv()` keeps one alive and never sees `None`. Result: tab closed,
  authenticated connection still up, possibly to a PROD host. ADR "Consequences" names the mechanism but not this outcome.
  Fix: capture `tokio::runtime::Handle::current()` in `connect()` and store it in `Connection` and each
  `ChannelWriter`; use it in `Drop`. Put a timeout around the spawned disconnect (it can block, see B1).
- **[russh]** `connect_stream` spawns the session task and runs `check_server_key` inside it (`mod.rs:1262`). If the
  caller drops the `connect()` future while a host-key card is open, that task stays parked in `broker.prompt`
  (`client.rs:187`) with the socket open until the broker answers. Fix: a drop guard in `connect_hop` that flips a
  watch; the handler selects on it and treats it as Cancel. Also state in the `Broker` docs that a prompt whose card is
  destroyed must resolve to `Cancel`.
- Test: drop a `Connection` from a thread with no runtime, with a reader task parked; assert the server sees the
  connection close. Same for dropping `connect()` during a host-key prompt.

### Majors

**M1. Keyboard-interactive attempt ledger can be bypassed. (major)**
`client.rs:908-956` with `client.rs:517-523`: `first_round` is cleared by an empty info-request (`client.rs:956`)
before any prompt was counted. On a second attempt that starts with an empty round, `ask(kind, false)` finds `n == 1`
and does not increment. So `Prompt.attempt` stays 1 and `may_retry` never reaches `MAX_ATTEMPTS`. With a broker that
opts into retries, a hostile server gets unlimited prompt rounds, and each prompt restarts the timeout
(`client.rs:92`). A broker that keys a release on `attempt == 1` would be fooled. Inert with the default
`allow_retry`. Fix: track "counted this attempt" in the outer loop of `auth_kbd` and pass that, not `first_round`.
Test: server sends empty round, then a prompt, then failure, three times; the fourth is never asked.

**M2. The broker interface is missing what the vault adapter needs. Fix before a second implementer exists. (major)**
- No outcome signal. The only "rejected" signal is `allow_retry`, a policy question, and it is skipped when the server
  withdraws the method (`client.rs:885-887`, short-circuit). The adapter cannot reliably call `mark_rejected`, and never
  learns "accepted". Add `Broker::outcome(&HopLabel, PromptKindTag, Accepted | PartialSuccess | Rejected)`.
- `Prompt` does not carry the hop's verified `HostKey` (only `host_key_first_use`). DES-005 B1 keeps room for
  fingerprints in the credential record; add `host_key` and `host_key_status` to `Prompt` now.
- No non-secret notices: "agent is waiting for touch/confirmation" (UI_SPEC rule 6 makes it an auth-card state) and
  the pre-auth banner (many sites require it shown before login; today it is only in `HopInfo` after success and lost
  on failure, `client.rs:483`). Add `Broker::notice(hop, Notice)`.
- `Answer` has no "skip this key": cancelling a passphrase card aborts the whole connection (`client.rs:787-790`), so a
  user cannot fall through to a password.
- Adapter rule to write down (not engine code): release only if `kind == Password && hop.is_target() && attempt == 1
  && !host_key_first_use` and scope, user and (later) host key match. Never for `KeyboardInteractive`.

**M3. Authentication timeout counts time the agent spends waiting for the user. (major)**
`client.rs:458-463`: only broker prompts pause the clock. A FIDO touch, `ssh-add -c`, or a Touch ID / password-manager
agent dialog longer than 15 s ends in "authentication timed out". Agent connect and `request_identities`
(`client.rs:696-699`) have no timeout of their own, so a hung agent fails the hop instead of being skipped.
Fix: short own timeout for agent connect/list (skip on expiry); pause the gate around each agent signature and emit
the notice from M2.

**M4. Server text is not sanitised to the DES-005 rule, and the prompt count is unbounded. (major)**
`broker.rs:61-73` and `client.rs:143-145` drop only `is_control()` characters. Bidirectional overrides and isolates
(U+202A–202E, U+2066–2069), zero-width characters and U+FEFF pass, and newlines are kept, so a server can lay out a
fake second "MyXterm" line inside the card. `client.rs:937-943` accepts any number of prompts in one round.
Fix: strip the format characters above; cap prompts per round (8) and fail the round beyond that; cap total lines.
The card must still render it under a fixed "Text from server (not verified)" label. `echo: true` on a prompt is also
server-chosen: the card should not un-mask a field on the server's word without saying so.

**M5. `add` replaces symlinks and loses concurrent updates. (major, data integrity)**
`known_hosts.rs:446-491`: rename-over replaces a symlinked `known_hosts` (stow, chezmoi and similar are common here)
with a regular file, and drops owner, ACLs and hard links. Read-modify-write with no lock loses an entry when two tabs,
two app instances or `ssh` itself write at the same time (ADR lists this as known). Restoring 30 tabs to new lab hosts
will hit it.
Fix: for *adding*, do what OpenSSH does: open with append, one `write` of the single line, fsync **[verify]**. That
keeps symlinks, ACLs and other writers' lines. Guard with a process-wide mutex. Keep temp+rename for the future
replace/remove API, with `canonicalize` first and a lock file. `read_bounded` (`known_hosts.rs:433-444`) should open
once and read through `take(MAX + 1)`, and refuse non-regular files.

**M6. Too many public-key offers; no way to choose the key. (major, functional)**
Up to 5 agent identities (`client.rs:707`) plus every key file (`client.rs:612`) are offered. OpenSSH servers count
each refused offer against `MaxAuthTries` (default 6) **[verify]**, so a user with a full agent is disconnected before
the password or MFA card appears. A user whose right key is sixth in the agent can never use it.
Fix: one budget for all public-key offers per hop (default 5); `HopConfig.identity_fingerprints` to offer only, or
first, the named keys (the `IdentitiesOnly` idea). Also `client.rs:737`: `Err(_) => continue` treats a dead transport
as "agent declined"; only continue on agent errors.

**M7. Blocking file I/O and a full re-parse on every connect. (major, performance rule)**
`client.rs:328` (`KnownHosts::load`, up to 32 MiB) and `client.rs:751` use `std::fs` inside async functions. On a
network home directory this blocks an executor thread without a timeout. Each connect re-parses the whole file and runs
HMAC-SHA1 over every hashed entry twice (`known_algorithms`, then `check`). With 10k hosts and a 100-tab restore that
is measurable. Fix: `spawn_blocking`, and a cache keyed by (path, mtime, length) shared across connections. Benchmark
in `benchmarks/` before claiming a number.

**M8. No closure signal, no reason, no record of what was negotiated. (major for wiring)**
`Connection::is_closed()` (`connection.rs:66-68`) must be polled, which the idle rule forbids. A connection with only
forwards or SFTP gets no event when keepalive gives up; the forward listener stays bound until the next accept
(`forward.rs:94-104`). `HopInfo` has no negotiated KEX/cipher/MAC/host-key algorithm and no "authenticated with"
(note `authenticate_none` success at `client.rs:596` means a hop can be up with no credential at all). The identity
strip, diagnostics (SSH-002) and the "never silent" rule for legacy algorithms need these.
Fix: `Connection::closed() -> impl Future<Output = CloseReason>` from the handler's `disconnected` callback; fill
`HopInfo` from `kex_done`; make forwards select on that future.

**M9. SHA-1 RSA user signatures are used without opt-in; RSA keys fail on servers without `server-sig-algs`. (major, policy)**
`client.rs:683-687`: `Ok(Some(h)) => h` passes `None` (SHA-1 `ssh-rsa`) when the server lists only `ssh-rsa`, so the
engine signs with SHA-1 silently. With no extension info it assumes SHA-256, and old gear then just rejects the key
with no explanation. The risk of a SHA-1 user signature is low, but the lib docs say legacy is off. Fix: refuse SHA-1
unless the hop's legacy opt-in allows it (§5), and say so in `tried` ("key X: server accepts only SHA-1 RSA signatures").

### Minors

- **F10. Auth is one linear pass** (`client.rs:605-632`). After a partial success nothing loops back, so
  `password,publickey` or `keyboard-interactive,password` orders fail. Loop (bounded) while a partial success adds methods.
- **F11. Passphrase asked once per hop**, not once per connection, when the same encrypted key is used on several hops
  (`client.rs:504`). Cache the decrypted key for the duration of `connect_chain`; it never leaves the machine.
- **F12. Secret hygiene.** `client.rs:873` and `client.rs:947` copy secrets into plain `String`s that russh owns; not
  zeroized. `Secret` and `Answer` derive `Clone` and a non-constant-time `PartialEq` (`broker.rs:153, 173`). Drop the
  derives outside tests; ask upstream for a zeroizing password API.
- **F13. Bounds.** `channel.rs:241`: 1024 queued events before a reply can be ~32 MiB; cap bytes (256 KiB).
  `connection.rs:172-174` is a 10 ms polling loop. `exec_output` has no time limit. `Keepalive.max_missed == 0` means
  "never give up" **[russh]** `mod.rs:1487`; reject or document. `forward.rs:115` channel open has no timeout, so a
  silent server can pin all 64 slots.
- **F14. `shell_quote`** (`channel.rs:209-212`) leaves `=` unquoted, so a first word like `A=1` becomes an assignment.
  Quote words containing `=`. Network-device CLIs need an explicitly named raw-command API; the argv API cannot
  express `show … | include …`.
- **F15. Forward policy.** `allow_non_loopback` (`forward.rs:66`) is a bool any caller sets. Add a connection-level
  policy (`ForwardPolicy::LoopbackOnly` by default, lockable by policy, always denied for PROD unless overridden with a
  confirm). Document that loopback is shared by all local users on multi-user machines (RDS, shared jump boxes).
- **F16. Hop label.** `HopLabel`'s `Display` (`broker.rs:41-50`) prints `user` raw; `config.rs:74-77` allows spaces,
  `@` and format characters in it. An imported session could make a jump prompt read like a target. Cards should
  render fields, not `Display`; tighten the user check to printable non-space characters.
- **F17. Windows agent [verify].** (a) `\\.\pipe\openssh-ssh-agent` (`client.rs:661`) can be created by any local user
  when the agent service is not running; check the pipe's owner before use. tokio's default is
  `SECURITY_IDENTIFICATION`, so impersonation is limited (read in tokio source). (b) `SSH_AUTH_SOCK` is ignored on
  Windows, but several agents set it to a pipe path. (c) Pageant falls back silently; record which agent answered.
  None of this has run on Windows.
- **F18. Agent forwarding: keep it out.** When it comes: per-host opt-in, never to jump hops, off for PROD without a
  confirm, and use `session-bind@openssh.com` (**[russh]** exposes the binding; the engine does not call it today, so
  destination-constrained agent keys will not work either).
- **F19. known_hosts details.** `line` has no file when several files are loaded (`known_hosts.rs:82, 120`). Any
  non-UTF-8 byte or a UTF-16 file (Windows PowerShell 5 redirection) fails every connection (`known_hosts.rs:442`);
  fail-closed is right, the message must say what to do. `HopConfig::validate` accepts hosts that
  `validate_host_for_entry` refuses. Stale `.known_hosts.myxterm-*.tmp` files stay after a crash. Private key files are
  not checked for group/world-readable modes.
- **F20. No replace/remove API.** UI_SPEC's changed-key "replace path" has nothing to call. Until it exists the
  Changed card offers Disconnect only. `UpdateHostKeys` is not supported; record it.
- **F21. Build and API surface.** `aws-lc-sys` on Windows needs CMake and NASM (or prebuilt objects, which are binary
  blobs in the supply chain) and extra tooling on ARM64 **[verify]**; "clean on six targets" in the ADR is `cargo deny`,
  not a build. `Error::Protocol` exposes `russh::Error` and `lib.rs:50` re-exports `SftpSession`, against ADR point 2.
- **F22. Defaults.** `ecdh-sha2-nistp256/384/521` exist in russh but are not in its default KEX list **[russh]**
  `negotiation.rs:165`; they are not legacy and many devices and FIPS hosts need them. `zlib` is advertised (after
  `none`); drop it unless asked for. No minimum RSA size is enforced that I could find. The client id carries the exact
  version. Host keys are not re-checked on rekey **[russh]** `mod.rs:2038`; low risk since rekey runs inside the
  authenticated transport.
- **F23. Missing release-gate tests** (my DES-005 §8 list, engine side): the jump hop never receives the target's
  password when both hops use passwords; a changed key on a *jump* hop sends nothing to anyone; canary-secret grep over
  logs and `Debug` output of every error; Unknown on a hop reached through a first-use jump; B1, B2, B3, B4, M1 tests.

## 3. Safe to wire into the app if…

For step 1 (auth cards) and step 2 (vault adapter):
- [ ] B2 fixed: unusable entries and BOM never downgrade a pinned host to first use.
- [ ] B3 fixed: `add` refuses anything but Unknown.
- [ ] B4 fixed: cleanup uses a captured runtime handle; cancelled connect resolves its prompt.
- [ ] M1 fixed, with its test.
- [ ] M2 interface changes made (outcome, host key in `Prompt`, notices, skip) before two brokers implement the trait.
- [ ] M4 sanitising and prompt cap; cards show server text under the fixed label.
- [ ] M5: `add` appends, is serialised in-process, and keeps symlinks.
- [ ] The vault adapter rule in M2 is a test, not a comment.
- [ ] Changed card: Disconnect only, no default accept, until F20 exists. First-use card: no default button, shows the
      hop position and "reached through jump X".

Additionally for step 3 (Files and tunnels on the engine):
- [ ] B1 fixed or the interim pump in place; forwards wait for the real fix.
- [ ] M8 closure signal (forwards and Files must learn the transport died without polling).
- [ ] F13 forward open timeout; F15 forward policy.
- [ ] Windows: a CI build of `crates/ssh` on x64 and ARM64, the agent pipe and Pageant exercised, known_hosts
      BOM/UTF-16/read-only cases tested. Until then: "not verified".

Can follow: M3, M6, M7, M9, F10–F12, F14, F16, F18–F23. M3 and M6 should land before the first external user.

## 4. What I would keep as is

- Refusing CA-only hosts instead of trust-on-first-use.
- Changed regardless of algorithm, with recorded types offered first.
- No `~/.ssh/config` in the native path.
- `Unknown` never persisted by connecting.
- The password prompt carrying no server text.
- The per-hop `host_key_first_use` flag: per hop is the right granularity, because a Known target is authenticated end
  to end even through a hostile or first-use jump.

## 5. SSH-015 (legacy algorithms) — design constraints

1. Per hop, never global: `HopConfig.legacy { kex_sha1, cbc, hmac_sha1, ssh_rsa_host_key, rsa_sha1_user_sig, gex_min_bits }`,
   all off. Each is a separate switch.
2. Legacy names are appended **after** the modern lists, so a capable server still negotiates modern crypto.
3. Never retry with legacy automatically after a negotiation failure (that is a downgrade an attacker can trigger).
   The error names what the server offered and which switch would allow it.
4. What was negotiated is in `HopInfo` (M8) and the identity strip shows a persistent "legacy crypto" tag for the pane.
5. A legacy opt-in on a PROD session needs the same confirm-with-diff as changing its host.
6. `ssh-dss` host keys: decide deliberately (feature flag or refuse with a clear message); today they fall into B2.
