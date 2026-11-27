Review ID: VAULT-102-R1
Author: Fable (claude-fable-5-2 subagent)
Date: 2026-11-27
Round: 1
Gates covered: vault (external password managers as credential sources), threat model

# MyXterm — External password managers (VAULT-102), Round 1

**Verdict.** The shape is right: reference in the keychain record, scope check before the fetch, structured argv, cleared environment, capped zeroizing stdout, no cache. It is acceptable as a *store-and-Test* increment. It is **not safe to wire into connecting** yet. There are four blockers for wiring (F1, F2, F3, F4) and one correctness bug that hands the KeePassXC master password to the wrong program on Windows (F5). The ADR's threat table also understates what a wrong binary receives (F6).

**Basis and limits.**
- Read: `crates/vault/src/external.rs` (all), `crates/vault/src/credentials.rs` (record v2, store, tests outline), `crates/vault/src/lib.rs` (`Secret`, errors), `apps/desktop/src/credentials_view.rs` (form, Test), the parts of `apps/desktop/src/text_input.rs` that hold the value, ADR-0003 with its addendum, DES-005 and its assessment.
- Nothing was compiled or run. No real `op`, `bw` or `keepassxc-cli` was involved, by me or by the author.
- Everything I say about vendor CLI behaviour (what `op` spawns, how long a 1Password authorization lasts, what `bw` prints, how Scoop/Chocolatey shims start their target, how Snap dispatches) is from memory of vendor documentation. Each is marked **[verify]** and needs a test against the real CLI before it is relied on.
- Line numbers are for the files as they were on 2026-11-27.

Severity: **blocker** = must be fixed before releases are wired into connecting. **major** = fix in this milestone. **minor** = fix when touching the code.

---

## 1. Executable discovery and trust (Q1)

**F1. The check on the executable does not separate users, and the pin is weaker than the ADR says. (blocker)**
`acceptable_executable` (`external.rs:819-836`) accepts any regular file with an execute bit that is not world-writable. It does not look at who owns the file, at group write, or at the directories above it.
- A `PATH` entry (or a standard directory) that another local user can write to gives that user code execution as the victim, with the master password or session key as input. The file they plant is mode 0755 and owned by them, so it passes. Sticky directories do not help; anyone can create a new file there.
- The pinned value is the *unresolved* candidate (`external.rs:806-812`, `517`). Checks follow symlinks, so the link's target can be swapped later and the pin still "matches". `available()` displays `canonicalize(exe)` (`external.rs:591`) but `fetch` executes `exe`. What is shown is not necessarily what runs.
- The pin is a path, not an identity. A replaced file at the same path is accepted silently.
- If the pinned file stops being acceptable, `executable()` (`external.rs:505-518`) silently searches again and can land on a `PATH` entry. So "a later `PATH` change can't swap it" is only true while the first file exists. Removing or chmod-ing it is enough.
- On Windows the function returns `true` for every file (`external.rs:832-835`).
- On Apple Silicon `/opt/homebrew/bin` is owned by the user, and on Intel `/usr/local/bin` is commonly group-writable. "Standard directory first" therefore adds no trust on macOS against same-user code. It only helps against a polluted `PATH`.

Fix:
1. Resolve once: canonicalize, then require the target's owner to be root or the current uid, no group/other write, and the same for every ancestor directory (allow root-owned sticky ancestors only above a directory that itself passes).
2. Pin an identity, not a name: `(original path, canonical path, dev, inode, size, mtime, owner)`. Re-stat before every spawn. Any difference is an error (`Error::ProviderChanged`), never a silent re-search.
3. Keep executing the original path where the tool dispatches on `argv[0]`. Snap's `/snap/bin/keepassxc.cli` is a link to the `snap` launcher **[verify]**; canonicalizing it would run the wrong thing, and the UI currently shows the launcher's path for it.
4. Later hardening (P1, record it): vendor signature check (macOS code-signing team, Windows Authenticode).

**F2. The path is shown after the binary has already run, only on success, and only if the user presses Test. (blocker for wiring; answers "show and confirm once": yes)**
`add_external` saves without any fetch (`credentials.rs:680-686`). `test_source` runs `--version` and then the fetch, and the UI prints the path in the success line only (`credentials_view.rs:417-428`). On failure no path is shown. A hijacked binary has received `BW_SESSION`, the `OP_*` variables or the KeePassXC password before the user could notice anything.

Fix: trust on first use, before first run.
- Before a provider's CLI is executed for the first time (Test or release), show: resolved path, link target if different, owner, and where it was found (standard directory or `PATH`). The user confirms once per provider.
- Store the confirmed identity from F1 in the OS keychain (a dedicated item), not in a TOML file.
- A changed identity blocks release and asks again in the Credentials tab, never silently and never as an in-pane one-key confirm.
- Show the path on Test failure too.
- Add a settings field for an explicit path per provider. `CliProvider::with_executable` exists (`external.rs:483`) but nothing in the app uses it. The search order (standard directories before `PATH`) will otherwise surprise a user who keeps a newer `op` in a private directory.

**F5. On Windows the Snap alias makes MyXterm run the KeePassXC GUI and write the database password to it. (major, correctness and secret handling)**
`executables()` returns `["keepassxc-cli", "keepassxc.cli"]` on every OS (`external.rs:86-92`). `locate` calls `set_extension("exe")` (`external.rs:806-809`), which turns `keepassxc.cli` into `keepassxc.exe`: the GUI application. In any searched directory that has `keepassxc.exe` but no `keepassxc-cli.exe`, the GUI is "found", started with `show -s -a password <db> <entry>`, and the typed database password is written to its stdin.

Fix: offer `keepassxc.cli` only on Linux. Build the Windows name by appending `.exe`, not with `set_extension`. Add a unit test for the produced candidate names per OS.

**F7. Windows lookup trusts environment variables and shim directories. (major)**
- `standard_dirs` reads `ProgramFiles`, `ProgramData`, `LOCALAPPDATA` and `USERPROFILE` from the environment (`external.rs:763-783`). A tainted launch environment redirects the "standard" directories, so they are no more trusted than `PATH`. Use the known-folder API.
- `WinGet\Links` and `scoop\shims` are user-writable. Scoop and Chocolatey entries are shims that start the real program as their own child **[verify]**. The pin then covers the shim, not the target, and killing "the direct child" kills the shim and leaves the real CLI running (see F12).
- `bw` installed through npm is `bw.cmd` and is never found. That is the right call, but the "not found" message should say so.

**F8. `PATH` is passed through to the child unfiltered. (major)**
`ENV_KEEP` contains `PATH` (`external.rs:686`). An npm-installed `bw` starts with `#!/usr/bin/env node` **[verify]**. `env` then searches the inherited `PATH`, including the relative and unsafe entries that `locate` was careful to skip. The hijack is moved one level down and the hijacker gets `BW_SESSION`.

Fix: give the child a constructed `PATH`: the executable's own directory plus the system directories, plus only those inherited entries that pass the directory check from F1. Also set the child's working directory to a fixed safe directory (`cmd.current_dir`); today it inherits MyXterm's, which matters for DLL search on Windows.

---

## 2. Environment (Q2)

**F6. A wrong or malicious binary receives far more than "the reference". The ADR is wrong on this point. (major, documentation and design)**
The ADR addendum says the CLI "can't receive more than the reference (and, for KeePassXC, the database password)". In fact:
- `bw` receives `BW_SESSION`, the key that unlocks the whole local vault.
- `op` receives every `OP_*` variable (`external.rs:738`). That includes `OP_SERVICE_ACCOUNT_TOKEN`, `OP_CONNECT_HOST`, `OP_CONNECT_TOKEN` and `OP_SESSION_*` **[verify names]**: full account tokens.
- `keepassxc-cli` receives the master password of the whole database.

Correct the threat table. This is the reason F1 and F2 are blockers.

**F9. `OP_*` and `BITWARDENCLI_*` prefix passthrough is too wide. (major)**
- `OP_CONNECT_HOST`/`OP_CONNECT_TOKEN` point `op` at another server. `OP_DEBUG` and `BITWARDENCLI_DEBUG` make the CLI print internals to stderr, which then reach an error message. `OP_CONFIG_DIR` and `BITWARDENCLI_APPDATA_DIR` move the configuration. `OP_FORMAT` can change output shape **[verify each]**.
- Fix: exact names only. Start with `OP_ACCOUNT` and `OP_BIOMETRIC_UNLOCK_ENABLED` for `op`, and `BITWARDENCLI_APPDATA_DIR` for `bw`. Service-account and Connect tokens only behind an explicit per-provider setting. Extend the test at `external.rs:1310` to assert that the token and debug variables are dropped.

**F10. `BW_SESSION` lives in MyXterm's environment for the whole process, and every child inherits it. (major)**
- The design requires the user to start MyXterm from an unlocked shell. On macOS a Dock launch cannot do that, so users will put `BW_SESSION` into a profile or `launchctl setenv`. That turns a session key into a permanent, machine-wide secret.
- Every local shell tab, every `ssh`, and later every plugin started by MyXterm inherits it, and it is in every Linux core dump of the app.
- `cmd.env("BW_SESSION", …)` (`external.rs:626-631`) copies the key into the `Command`'s map and into the `envp` block std builds. Neither is wiped. That is unavoidable with `std::process`, but it means "held only in `Secret`" is not true for this value. Say so.
- Fix: read `BW_SESSION` once in `main`, before any thread starts, into a `Secret`, remove it from the process environment, and hand it to `CliProvider` (the `Session::Fixed` path already exists). Add an in-app "paste session key" masked field (kept in memory for the process only) as the supported way for Dock launches. Explicitly strip `BW_SESSION` and `OP_*` tokens from the environment of local shells and `ssh` children unless the user opts in.

**F11. Inherited file descriptors are not controlled. (major, unverified)**
`env_clear` does nothing about descriptors. Rust's own files are close-on-exec, but descriptors opened by C libraries or PTY code may not be. A provider CLI that inherits another tab's PTY master, the askpass socket or the keychain connection is a cross-session break (CLAUDE.md §5). I did not check how the PTY layer opens its descriptors.

Fix: add a fake-CLI test that lists its own open descriptors and asserts only 0, 1 and 2, run from inside the desktop app's process (not just the vault unit tests). If anything leaks, close in the child (a small helper crate, since `vault` forbids `unsafe`).

Grandchildren: on Unix they inherit the cleaned environment and sit in the killed group unless they call `setsid`. On Windows see F12.

Locale: `LANG` and `LC_ALL` pass through, so localized stderr breaks the phrase matching in `failure` (F16).

---

## 3. stdout and stderr (Q3)

What is sound: `read_capped` never reallocates (`external.rs:861-879`); the chunk and both buffers are zeroizing; the stdout `Vec` moves into `Secret` without a copy (`external.rs:658-666`); overflow kills and rejects; stderr is drained so the child cannot block.

**F13. Redaction is whole-blob only, and it works as an oracle. (major)**
- On a failed run the entire stdout is one needle (`external.rs:1012-1016`). If stdout was `secret\nwarning text`, a stderr that echoes only the secret is not redacted.
- Short needles are replaced everywhere. A two-character database password or a secret equal to a common word turns the message into a pattern of `***` that reveals where the secret occurs in a known template. Screenshots and bug reports then leak it.
- Redaction runs before control characters are replaced (`sanitize`, `external.rs:1026-1072`). `sec\x1bret` is not matched and then becomes `sec ret`.
- Fix: strip control and format characters first; split stdout into lines and use each as a needle; and if *any* needle of at least one byte occurs in stderr, withhold the whole CLI text ("the CLI's message was withheld because it contained the secret"). Do not print a partially starred message at all.

**F14. A successful exit with any non-empty stdout is taken as the password. (major)**
`fetch` (`external.rs:655-666`) accepts multi-line output, update notices or a multi-line field (`op read` on a note or a key) and `resolve` only checks 1–1024 bytes (`credentials.rs:634-646`). For `Kind::Password` the value goes to a server, and a newline cannot pass through askpass anyway.

Fix: after trimming, reject values containing `\n`, `\r` or NUL for passwords, with a message that names the cause without the value. With that rule `trim_one_newline` can no longer eat a real trailing newline.

**F15. CLI-controlled text is embedded in MyXterm's own instructions. (major; answers "can stderr be spoofed": yes)**
`failure` (`external.rs:1088-1127`) builds strings like "Bitwarden is locked or not logged in (`<300 characters from the CLI>`); run `bw unlock` in a terminal…". The inner text is controlled by the CLI and, more realistically, by whoever the CLI quotes: a self-hosted or compromised Bitwarden server's error text, item or vault titles written by another member of a shared vault. It appears in the same style and sentence as MyXterm's advice to run commands in a terminal. That is a ready-made social-engineering slot, and at the next step it will sit in an in-pane sign-in card.

Fix:
- Make the errors structured: `Error::Provider { kind, class, code, cli_text }` and `Error::Locked { kind, cli_text }`. No pre-formatted sentence in the vault crate.
- The UI shows MyXterm's own hint as the message. The CLI text goes into a separate, labelled, collapsed "what the CLI printed" block in monospace, never in a headline, toast, tab title or log.
- Extend `is_unsafe_char` (`external.rs:151-153`) with U+200B–U+200F, U+061C, U+FEFF, U+00AD and the tag block; the same function guards the references shown in the UI.

**F16. Phrase matching is too broad and unverified. (major)**
- `lower.contains("session")` classifies any Bitwarden error mentioning a session as locked. `lower.contains("authorization")` turns "you dismissed the prompt" into "isn't signed in" (`external.rs:1099-1113`).
- The variant *will* drive decisions once this is wired (retry, re-prompt for the database password), whatever the comment says. A spoofed or misread "wrong password" becomes a master-password prompt loop.
- Fix: classify without stderr. After a failure run a second, secret-free probe: `bw status` (JSON with a status field) and `op whoami` **[verify]**; for KeePassXC use the exit status plus "a password was supplied". Set `LC_MESSAGES=C` and `LANGUAGE=C` for the child. Cap automatic re-prompts at one.

**F17. Smaller points. (minor)**
- `Error::Invalid` for a missing database prints the full path including the home directory (`external.rs:250-253`); keep it out of logs.
- `available()` maps a failed `--version` through `failure`, so a version probe can report "locked".
- The Test line shows the secret's length (`credentials_view.rs:420-422`). DES-005 §8.1 says never show the length. Say "a value was received".
- Add `-q` and a `--` separator to the `keepassxc-cli` argv **[verify]**; drop `-s`, which `-a` makes redundant.
- An entry path may be 512 *characters* (up to 2048 bytes), a database path 1024 bytes, and the record cap is 2560. The failure message then says "secret plus host scope is N bytes", which is misleading (`credentials.rs:292-300`).

---

## 4. KeePassXC master password (Q4)

In the vault crate the path is good: `Secret` → one zeroizing line buffer → the pipe → dropped (`external.rs:634-654`, `937-946`). Never argv, never environment. The timeout starts after the prompt returns.

**F3. The master password is typed into a general `TextInput`, and copies remain. (blocker for the in-pane prompt; major for Test today)**
Yes, copies are left behind:
- Every keystroke builds a new `String` and a new `SharedString` and frees the previous one without wiping (`text_input.rs:427-429`, `452-454`). A 20-character password leaves about 20 freed prefixes on the heap, plus the concatenation temporaries.
- `take_text` makes one more copy and frees the `SharedString` without wiping (`text_input.rs:751-759`). Only the final `String` ends up inside a `Secret`.
- `text_for_range` hands the real content to the platform input handler even when the field is masked (`text_input.rs:342-351`). Input methods and accessibility clients can read it.
- Composition (`replace_and_mark_text_in_range`) is active in masked fields and skips the control-character filter and the length cap.
- In `submit`, the confirmation copy `again` is dropped without wiping (`credentials_view.rs:452-467`).

DES-005 §9.2 asked for a dedicated secure field and the decision table marked it "Required". It was not built, and VAULT-102 now routes a *vault master password* through the general field. Fix: a `SecretInput` with a fixed-capacity zeroizing buffer edited in place; `take()` returns `Secret`; no `String` anywhere; masked fields return nothing from `text_for_range`, refuse composition, and enable secure keyboard entry on macOS while focused. Use it for the Test field, the stored-secret fields and the future in-pane prompt.

**F18. Prompt design for connecting. (major)**
- The prompt must name the database file *and* the executable that will receive the password, or rely on the confirmation from F2. Today the text is only "Password for the KeePassXC database `<file>`" (`external.rs:644`).
- `UnlockPrompt` is a blocking callback with no cancel or timeout of its own (`external.rs:331`). While the user types, the fetch thread cannot see `ctx.cancel`. The broker must resolve the callback on cancel.
- "Never cached" means 30 restored tabs ask 30 times. Users will answer with a weak master password or the clipboard. Decide and record one rule, for example: one prompt per database per user-initiated batch, with the `Secret` held only until the releases queued at that moment are done and for at most 30 s. This is a deliberate exception to "wiped after one use" and needs an ADR line.
- With an empty Test field the result is "cancelled; nothing was sent" (`credentials_view.rs:400-411`). Say "enter the database password to test".
- Databases with a key file or a hardware key are not supported; say so in the form instead of failing with "wrong password or key file".

---

## 5. Reference integrity (Q5)

**Index hint mismatch: fails closed. Confirmed.** Every path that reaches a secret goes through `record()` (`credentials.rs:547-561`), which compares kind and provider and returns `Inconsistent`. A v2 record with a source and a non-empty secret is rejected (`credentials.rs:372-379`). Older builds reject `MXK\x02`. The order in `release_for_host_with` is rejected mark → record → scope → fetch (`credentials.rs:612-631`). Good.

**F4. The reference is protected against edits to `credentials.toml`, not against edits to the keychain item, and for external sources that is a new attack. (blocker for wiring)**
- On Windows and Linux any process of the same user can rewrite the item (DES-005 §4.8); on macOS with an ad-hoc signature the access list is weak. There is no integrity check on the record. The hint only carries the provider *kind*, so swapping one `op://` reference for another, or widening `hosts`, keeps the hint consistent.
- For a stored secret this gave an attacker nothing new: whoever can write the item can read the secret. For an external source it does. Same-user code that cannot get past 1Password's biometric prompt can rewrite the record to "reference = the production root item, hosts = attacker's host". At the next connect the user sees the prompt they expect, approves it, and MyXterm sends the secret. MyXterm becomes a confused deputy for the password manager's own user-presence check.
- A 1Password authorization also stays valid for a while after one approval **[verify: about 10 minutes of inactivity]**, and Bitwarden with `BW_SESSION` never asks. So inside that window any reference can be read with no prompt at all.

Fix before wiring:
1. The in-pane card shows, before the fetch starts, the provider, the reference summary, the user name and the target host: "Fetch `op://…` for `user@host`". The user-initiated connect is the consent; auto-reconnect and restore wait for a key press (DES-005 §4.6).
2. Refuse an empty host scope for external credentials (`add_external`, `update`). "Any host" plus a redirectable reference is too much.
3. Enforce `require_presence` (the app-level gate) for external credentials too, and default it on for Bitwarden, where nothing else asks.
4. With VAULT-002, authenticate the record with a key derived from the master password. Record this as the durable fix.

**F19. `secret()` / `secret_with()` fetch from a provider with no host check. (major)**
`credentials.rs:592-600`. The comment says "e.g. a key passphrase". Nothing stops a caller using it for a login password, and with external sources this is an unscoped route to the provider. Fix: return an error for `Kind::Password` (or rename to `passphrase_unscoped` and check the kind).

**F20. Smaller points. (minor)**
- `update` from stored to external destroys the stored secret (`credentials.rs:764-768`). The UI for it is not built; when it is, confirm and name the sessions that use the credential.
- The rejected mark is memory-only, so a restart re-sends a rejected external password once more. With external sources `rotate` cannot clear it either. Consider persisting a "rejected at" flag in the record.
- 1Password references are by name. In a shared vault another member can create a second item with the same title (the fetch then fails) or replace the item. Offer to resolve and store ids at Test time (P1).

---

## 6. Process control (Q6)

**F12. Windows: killing the direct child is not enough, and the reader threads then never end. (major on Windows)**
With a Scoop or Chocolatey shim (both in `standard_dirs`) the direct child is the shim **[verify]**. `kill_tree` (`external.rs:845-857`) kills it; the real `op.exe` lives on, possibly still showing a Windows Hello prompt, and keeps the pipe ends open. The reader threads are "not joined on the error paths" (`external.rs:969-970`) and block forever, each holding a buffer that may contain the secret. Every timeout or cancel leaks two threads and one orphan.

Fix: a Job Object with kill-on-close for the child (small helper crate with the needed `unsafe`, or a vetted crate). Do not ship Windows releases of this feature without it.

**F21. Unix: `killpg` can be sent after the child was reaped. (major, narrow race)**
The loop reaps the child with `try_wait` and keeps waiting for the readers (`external.rs:972-1002`). If a descendant left the group and still holds a pipe, the group may be empty and the pid free for reuse for up to 60 s. `kill_tree` then calls `killpg` on that number. Fix: observe the exit with `waitid(…, WNOWAIT)` so the pid stays reserved until the kill decision, and reap afterwards.

**F22. A helper that keeps the pipes open turns a successful fetch into a 60 s timeout. (major, unverified)**
The loop needs both readers to finish. `op` can start a background helper **[verify]**; if it inherits stdout or stderr, the secret arrives, the child exits 0, and MyXterm waits a minute and reports `Timeout`. Fix: after the direct child exits, give the readers a short grace period (about 250 ms), then take what stdout holds and kill the group. That needs readers that can be stopped (non-blocking descriptors with `poll`), which also fixes the thread leak in F12.

**F23. The API forces the fetch onto whichever thread holds the store. (blocker for wiring, small change)**
`release_for_host_with(&self, …)` reads the keychain, checks the scope and runs the CLI in one synchronous call (`credentials.rs:612-631`). The store lives in a UI entity. A direct call at connect blocks the UI thread for up to 60 s behind a biometric prompt. The Test button avoids this only because it clones `providers` and bypasses the store.

Fix: split it. `prepare_release(id, host) -> PendingRelease` does the rejected, record and scope checks and returns the user name plus either the stored secret or the reference. `PendingRelease::fetch(&Providers, &FetchContext)` runs off the UI thread. Re-check a store generation counter before the secret is used, so an edit or delete during the fetch cancels the release.

**Can a hung `op` block the UI?** Not through Test: it runs on the background executor, the form's close and source switch set the cancel flag, and the kill follows within 5 ms. But:
- **F24. (major)** A blocked fetch occupies a background-executor worker for up to 60 s. Thirty restored tabs can occupy every worker and stall unrelated background work. Use a dedicated thread per provider with a serial queue. That also yields one biometric prompt at a time instead of a stack.
- **F25. (minor)** `run` polls every 5 ms (`external.rs:1001`): 200 wake-ups per second per waiting fetch, for up to a minute. Block in `wait` on the fetch thread and use a watchdog with a condition variable for timeout and cancel.
- **F26. (minor)** While Test runs there is no Cancel control; the only way out is closing the form.
- **F27. (minor)** After a kill, the 1Password prompt may stay on screen and a late approval may authorize later reads **[verify]**. Say in the UI that the request was abandoned.
- **F28. (minor)** The timeout must fit inside the server's login grace time, because the fetch has to happen after host-key confirmation, at the password prompt. Many network devices allow 30–60 s. Make the budget per session, show a countdown, and fail before the server does.

---

## 7. Threat-model gaps (Q7)

| Threat | Status | Needed |
|---|---|---|
| **Wrong or malicious CLI** | Understated in the ADR (F6). It gets a vault-wide key or the master password, can return any value, can stall, and can put text in our UI (F15). | F1, F2, F9, F15. State plainly that a confirmed CLI is fully trusted with that provider's vault. |
| **Compromised password-manager account or shared vault** | Not in the ADR. The scope still decides *where* a value goes, so a vault collaborator cannot redirect it. They can change *what* is sent (lockout, or a wrong account's password) and inject text through titles and server errors. | F14, F15, F20 (ids), the existing one-release-per-connection rule and rejected mark. |
| **Machine shared between OS users** | Missing owner checks (F1). Also: argv is visible to every local user through the process list, and it contains the vault and item names, the item UUID, or the database path and entry path. | F1. Document the metadata exposure; for `op`, consider passing the reference on stdin through `op inject` **[verify]**. |
| **Shared OS account or unattended unlocked desk** | `BW_SESSION` and the 1Password authorization window mean no prompt at connect. | Presence gate for external credentials (F4.3), app idle lock, strip tokens from child shells (F10). |
| **Same-user malware** | Confused deputy through the keychain record (F4). Also reads `BW_SESSION` from the process environment. | F4, F10. |
| **Logs** | No logging framework yet, so no leak today. The errors are pre-formatted strings that include CLI text (item names, account e-mail, home paths). The first `log::error!("{e}")` at connect will write them to disk. | Structured errors (F15); rule "CLI text and references are never logged, only provider, class and exit code"; canary test over the log after a full connect (DES-005 §9.4). |
| **Crash dumps and swap** | Nothing done (DES-005 §9.5, §9.6 still open). With VAULT-102 the process may hold a master password and, always, `BW_SESSION` in its environment block. | Core limit 0 and non-dumpable at start (also blocks same-user memory reads on Linux); remove `BW_SESSION` from the environment (F10); best-effort memory lock for `Secret`. |
| **Unverified vendor behaviour** | Whether `op` works at all from a GUI parent with no terminal and stdin closed, how it names the requester in its prompt, and every stderr phrase are unknown. | A manual test protocol with throw-away vaults on all three OSes before any claim of support. Until then the feature is "not verified" in `features.toml`. |

---

## 8. Safe to wire if… (Q8)

Releases may be connected to the in-pane sign-in when all of these are true:

1. **Binary trust.** Owner and ancestor checks, identity pin, no silent re-search (F1). First-run confirmation of path and owner, stored in the keychain, shown before execution (F2). Windows name bug fixed (F5). Child `PATH` constructed, working directory fixed (F8).
2. **Environment.** Exact-name allowlist for `OP_*` and `BITWARDENCLI_*` (F9). `BW_SESSION` taken out of the process environment at start and not inherited by shells or `ssh` (F10). Descriptor-inheritance test green inside the desktop app (F11).
3. **Secret input.** `SecretInput` exists and is the only field that ever holds a database password or stored secret (F3).
4. **Consent and scope.** The card names provider, reference, user and host before the fetch; only a user-initiated connect starts one; restore and reconnect wait for a key (F4.1). No empty scope for external credentials (F4.2). Presence gate enforced, on by default for Bitwarden (F4.3). `secret()` refuses login passwords (F19).
5. **Threading.** `prepare_release` / `fetch` split with a generation re-check (F23). Dedicated per-provider fetch thread with a serial queue; no fetch on the UI thread or the shared background pool (F24). Cancel is wired to tab close, connect cancel and app quit, including while the unlock prompt is open (F18).
6. **Output handling.** Passwords with newlines or NUL rejected (F14). Withhold-on-match redaction (F13). Structured errors with CLI text in a separate block, never logged (F15). Classification by a secret-free status probe, not by phrases (F16).
7. **Process control.** `WNOWAIT` before `killpg` (F21). Grace period after child exit and stoppable readers (F22). Windows Job Object, or the feature stays off on Windows (F12).
8. **DES-005 rules still hold with external sources:** release only at a client-generated password prompt after host-key confirmation, at most once per connection, never to a jump hop, never for keyboard-interactive, rejected mark honoured. Add the release-gate tests from DES-005 §9.11 with a fake provider, plus: out-of-scope host never starts the CLI (exists), provider failure never falls back (exists), a changed binary identity never runs, canary absent from logs and errors after a full connect.
9. **Real CLIs.** Each provider exercised by hand against a throw-away vault on macOS, Windows and Linux: locked, unlocked, prompt dismissed, wrong database password, timeout, cancel, update notice present. Results recorded as verified or not verified per OS. Nothing is claimed beyond that.
10. **Documents.** ADR addendum corrected (F6, "pinned for the process", "no orphans" only on kill paths, Windows gaps). The KeePassXC batch rule (F18) decided and recorded.

Items 1–5 and 8 are the hard gate. Item 7 on Windows may instead be met by leaving external sources disabled there.

---

## 9. Finding index

| # | Severity | Short title |
|---|---|---|
| F1 | blocker | Executable check ignores owner, directories, link target; pin is a name and silently re-resolves |
| F2 | blocker | Path shown only after the binary ran; no confirm-before-first-run |
| F3 | blocker (in-pane prompt) | Master password in general `TextInput`; unwiped copies; readable by input methods |
| F4 | blocker | Keychain record can be rewritten; confused deputy for the provider's presence check |
| F23 | blocker | Release API runs the CLI on the caller's (UI) thread |
| F5 | major | Windows: `keepassxc.cli` → `keepassxc.exe`, password written to the GUI |
| F6 | major | ADR understates what the CLI receives |
| F7 | major | Windows standard directories from environment; shims |
| F8 | major | Unfiltered `PATH` passed to the child (`env node`) |
| F9 | major | `OP_*` / `BITWARDENCLI_*` prefix passthrough |
| F10 | major | `BW_SESSION` in the process environment, inherited by every child |
| F11 | major | Descriptor inheritance not tested |
| F12 | major | Windows: no tree kill; reader threads and orphans leak |
| F13 | major | Redaction is whole-blob and an oracle |
| F14 | major | Any stdout on exit 0 is "the password" |
| F15 | major | CLI text embedded in MyXterm's instructions |
| F16 | major | Phrase matching broad, localized, unverified |
| F18 | major | Unlock prompt: target binary, cancel, batching |
| F19 | major | `secret()` reaches providers without a host check |
| F21 | major | `killpg` after reap |
| F22 | major | Helper holding pipes turns success into timeout |
| F24 | major | Fetches occupy shared background workers |
| F17, F20, F25–F28 | minor | Messages, length display, argv details, polling, cancel control, grace time |
