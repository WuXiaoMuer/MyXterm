# VAULT-102 R1: Claude's response

Fable's review: [`VAULT_102_R1.md`](VAULT_102_R1.md) (not edited here). This file is Claude's response, one entry per finding, with the test that covers each fix.

Scope of this round was set by the coordinator: F1, F2, F4, F5, F6, F8–F10, F12–F16, F19, F21–F24 and the Test wording. Everything else is recorded with a reason.

Test names are in `crates/vault/src/external.rs` (`ext`) or `crates/vault/src/credentials.rs` (`cred`) unless noted. All tests are real runs on the dev Mac (macOS 26.6, arm64). The fake-CLI tests are Unix only.

## Fixed

### F1 · executable trust (blocker)
- `inspect` checks the canonical file and every folder above it, plus every folder above the link if `found_at` is a link:
  - owner must be the current uid or root;
  - no group/world write;
  - a root-owned sticky folder is allowed only above the file's own folder.
- The pinned identity is `ExecIdentity`: found path, canonical path, executed path, owner, dev, inode, size and mtime (seconds + nanoseconds).
- Windows has no owner check yet; identity there is path + size + mtime. Windows is disabled anyway (F12).
- Before every run, `verify()` re-inspects the file and compares it with the confirmed identity. A difference is `Error::Untrusted(Changed)`.
- **No silent re-search.** `CliProvider::found` is set once. A vanished file is `Untrusted(Missing)` ("MyXterm doesn't search for another one on its own"). Only `forget()` searches again; it is an explicit action and not yet in the UI.
- **What runs.** The executed path is the canonical file. The exception is launchers that dispatch on their name (the file names differ, e.g. Snap's `/snap/bin/keepassxc.cli` → `snap`), which keep the found path. The UI shows the executed path.
- Tests:
  - `ext::fake_cli::unsafe_owner_or_permissions_are_refused_before_anything_runs`: g+w file, g+w folder, link in a g+w folder, not executable, root-owned `/bin/sh` accepted.
  - `ext::fake_cli::nothing_runs_before_confirmation_and_a_changed_file_is_blocked`: a replaced file never runs.
  - `ext::fake_cli::the_found_executable_is_pinned_and_never_searched_again`.
  - `ext::exec_identity_round_trips_and_compares`.
- Not done: vendor signature checks (P1, as Fable suggested). An explicit per-provider path setting has the API (`CliProvider::with_executable`) but no UI.

### F2 · confirm before first run (blocker)
- Nothing runs until the user has confirmed the identity. Both `available()` and `fetch()` call `verify()` first.
- **Test flow in the Credentials tab:**
  1. `CredentialStore::provider_status(kind)` runs nothing.
  2. If the program isn't confirmed or has changed, a card shows:
     - the program (canonical path);
     - where it was found (standard install folder or `PATH`) and the link path;
     - the owner;
     - for a changed file, the previous file and its size;
     - what the program will receive.
  3. **Trust and test** calls `confirm_provider(&identity)`. That re-checks the file is still the same, stores the identity, and only then runs the Test.
- **Where it's stored:** the OS keychain, item `trust.<provider>`, through the same `SecretStore` (TOML-encoded identity). It is not a secret, but it is integrity-relevant, so it doesn't go in a file. It is never in `credentials.toml`.
- A release with an unconfirmed or changed program fails in `prepare_release`, before any card or fetch.
- The program path is shown on Test failure too.
- Tests:
  - `cred::an_unconfirmed_or_changed_executable_blocks_the_release`: keychain item written, not in the index, survives reload; a change blocks; a stale identity can't be re-confirmed; `forget_provider` deletes the item.
  - `ext::fake_cli::nothing_runs_before_confirmation_and_a_changed_file_is_blocked`.

### F4 · scope and consent (blocker, partly)
- **Scope required.** An empty host scope is refused for external credentials in `Credential::validate`. That covers `add_external` and `update`, and a keychain record rewritten to an empty scope decodes as malformed (`Error::Backend`), never as "any host".
- **Card API.** `prepare_release(id, host) -> PendingRelease` carries the provider, reference (`source`), user name, host, label and the confirmed executable. `card_text()` gives "Fetch op://… from 1Password for user@host".
- Tests:
  - `cred::external_credentials_need_a_host_scope`.
  - `cred::prepare_checks_scope_and_rejected_before_any_fetch_and_describes_the_card`.
- **Deferred:**
  - The in-pane card itself and the "restore/reconnect waits for a key" rule. These come with the sign-in broker; release isn't wired into connect yet.
  - Enforcing `require_presence` for external credentials and defaulting it on for Bitwarden. The presence gate doesn't exist yet (DES-005 B5).
  - Record authentication. That is VAULT-002, as Fable says.

### F5 · Windows `keepassxc.cli` → GUI (major)
- `ProviderKind::file_names(os)` gives exact names. Windows names are built by appending `.exe`, never with `set_extension`. `keepassxc.cli` is offered only on Linux.
- Test: `ext::candidate_names_per_os` (all four OS variants on every host; never `keepassxc.exe`).

### F6 · ADR understated what the CLI gets (major)
- The ADR-0003 addendum is rewritten. It now has a "What a confirmed CLI receives (corrected)" section: `bw` gets the whole-vault session key, `op` acts with the app's authorization, `keepassxc-cli` gets the master password. It states that a confirmed CLI is fully trusted with that provider's vault.
- It also corrects "pinned for the process", says "no orphans" only on kill paths, and lists the remaining exposure: `BW_SESSION` in our own environment block, unwiped `std::process` copies, argv in the process list.

### F8 · inherited `PATH` (major)
- The child gets a rebuilt `PATH`: the executable's own folders, the vendor's standard folders that pass the folder check, and `/usr/bin:/bin:/usr/sbin:/sbin`. The inherited `PATH` is never used.
- The working directory is `/`.
- Test: `ext::fake_cli::op_stdout_is_the_secret_argv_is_exact_and_env_is_rebuilt`: the first entry is the executable's folder, all entries absolute, `PWD=/`.

### F9 · `OP_*` / `BITWARDENCLI_*` prefixes (major)
- Exact names only: `OP_ACCOUNT` and `OP_BIOMETRIC_UNLOCK_ENABLED` for `op`; `BITWARDENCLI_APPDATA_DIR` for `bw`.
- Also dropped now: `LC_ALL` (it would override `LC_MESSAGES=C`), `TMP`, `TEMP`, `DISPLAY` and `WAYLAND_DISPLAY`.
- Tests: `ext::environment_is_an_exact_allowlist` (Connect, service-account, debug, config-dir and `OP_SESSION_*` variables asserted dropped). The fake CLI also asserts `OP_SERVICE_ACCOUNT_TOKEN` is empty.
- Not done: an opt-in setting for service-account or Connect tokens.

### F10 · `BW_SESSION` in the process environment (major)
- `external::capture_launch_session()` runs first thing in `main`. It reads `BW_SESSION` once into a `Secret`, and `CliProvider` uses that copy.
- **Children never inherit it:**
  - The terminal PTY sets it to empty. alacritty's tty layer can only override, so it is blanked rather than removed; this covers local shells and ssh tabs.
  - The other spawn sites call `env_remove("BW_SESSION")`: tunnels (`ssh -N` and `ssh -O exit`), the Files panel `ssh`, remote desktop launchers, network tools, the WSL probe and `sw_vers`.
  - The same list is `external::CHILD_ENV_BLANK`.
- Test: `myxterm-terminal::tests::shells_never_get_a_bitwarden_session_key`.
- **Deviation.** The variable is not removed from MyXterm's own environment block. `std::env::remove_var` is `unsafe` in Rust 2024, and every crate here is `#![forbid(unsafe_code)]`. This is documented in `capture_launch_session` and in the ADR.
- Not done: the in-app "paste session key" field for Dock launches.

### F12 · Windows tree kill (major)
- Not possible without `unsafe` (Job Objects), so external sources are **disabled on Windows**:
  - `external::SUPPORTED` is false there.
  - `fetch`, `available`, `add_external` and `prepare_release` return `Problem::UnsupportedOs`.
  - The UI note says so.
- Cross-checked with `cargo clippy --target x86_64-pc-windows-msvc`; never run on Windows.

### F13 · redaction oracle (major)
- Unsafe characters are removed first, from both the CLI text and the needles. Needles are the typed password and every line of stdout on a failed run.
- If any needle occurs, the whole CLI text is withheld (`CliText::Withheld`). Nothing is partly starred.
- Test: `ext::cli_text_is_cleaned_capped_and_withheld_whole_on_any_secret` (a needle split by ESC, a multi-line stdout).
- Fake-CLI tests: a KeePassXC wrong password echoed on stderr, and stdout echoed on stderr after a failure.

### F14 · any stdout taken as the password (major)
- After the single trailing newline is trimmed, any byte < 0x20 or 0x7f rejects the value (`Problem::BadValue`). The message names the cause, not the value.
- Test: `ext::fake_cli::multi_line_or_control_values_are_rejected` covers four cases, including `pass\n\n` and `\r`.

### F15 · CLI text inside MyXterm's instructions (major)
- The errors are structured:
  - `Error::Locked { provider, cli_text }`
  - `Error::Provider { provider, problem, cli_text }`
  - `Error::Untrusted(Box<Untrusted>)`
- `Display` is MyXterm's own sentence only. The CLI text is reachable only through `Error::cli_text()`. `CliText`'s `Debug` prints only a character count, so a stray `{:?}` doesn't log it.
- The UI shows the CLI text in a collapsed block labelled "What the CLI printed (untrusted text, not from MyXterm)".
- `is_unsafe_char` now also covers U+00AD, U+061C, U+200B–U+200F, U+2060–U+2069, U+FEFF and the tag block. It guards references too.
- Tests:
  - `ext::errors_never_carry_cli_text_or_secrets_in_display`.
  - `ext::fake_cli::nonzero_exit_keeps_cli_text_apart_and_withholds_secrets`.
  - `ext::op_refs_are_validated` (new format characters).

### F16 · phrase matching (major, partly)
- No stderr wording is matched any more.
- Bitwarden: a failure runs `bw status --nointeraction` and reads `"status":"locked"` or `"unauthenticated"`.
- `op` and KeePassXC failures are a plain `Problem::Exit(code)`. MyXterm's message covers the likely causes ("locked or CLI integration off"; "wrong password, key file, or no such entry").
- `LC_MESSAGES=C` and `LANGUAGE=C` are set for the child.
- Test: `ext::fake_cli::bitwarden_needs_a_session_and_classifies_by_status_probe`. A "locked" status gives `Locked`; stderr saying "locked" while the status says unlocked gives a plain failure.
- Not done: an `op whoami` probe. I didn't add it because it may itself raise a biometric prompt **[verify]**. The "cap re-prompts at one" rule belongs to the broker.

### F19 · `secret()` without a host check (major)
- `secret()` now serves stored key passphrases only. It refuses `Kind::Password` and external sources. `secret_with` is removed.
- Test: `cred::secret_is_only_for_stored_key_passphrases` (0 provider calls). Older tests now go through `release_for_host`.

### F21 · `killpg` after reap (major)
- `waitid(WNOWAIT)` isn't available on macOS, so the runner never kills after a reap. The group is killed only while the CLI is unreaped (its pid, and so the group id, is still reserved). After exit, MyXterm only closes its pipe ends.
- Covered by `ext::fake_cli::timeout_kills_the_cli_and_its_children` (the grandchild dies with the group) and the F22 test.

### F22 · helper holding the pipes (major)
- Both pipes are read with `poll` on the worker thread; there are no reader threads (this also removes Fable's F12 thread leak on Unix).
- After the CLI exits, helpers get `EXIT_GRACE` (250 ms). Then our ends are dropped, and the captured output stands.
- Test: `ext::fake_cli::a_helper_holding_the_pipes_does_not_turn_success_into_a_timeout`. A background `sleep 20` holds stdout and the fetch succeeds in well under 8 s.
- Not done: the helper itself keeps running (it may have left the group, and we don't kill after reap). This is documented.

### F23 / F24 · release API on the caller's thread; shared pool (blocker / major)
- The release is split into three steps:
  1. `prepare_release` is synchronous and cheap.
  2. `CredentialStore::fetch(&pending, FetchOptions) -> FetchHandle` queues the work on a `FetchQueue`.
  3. `finish_release(pending, secret)`.
- `FetchQueue` has one named worker thread per provider (`myxterm-fetch-onepassword`, …), started on first use. It is serial (one biometric prompt at a time), with a bounded queue of 32 (`Problem::Busy` when full), and catches panics.
- `FetchHandle` is a std `Future`: the worker wakes the caller's executor, so no pool thread blocks. Dropping it cancels.
- `finish_release` re-checks the store generation. If anything changed, it re-runs the checks and refuses if the source or user changed (`Inconsistent`), or if the credential is gone.
- `release_for_host_with` is removed. `release_for_host` refuses external sources, so nothing can block a caller.
- The UI Test uses the queue too, and has a Cancel control while running (F26).
- Tests:
  - `ext::fake_cli::queue_runs_off_the_callers_thread_serially_and_cancels`.
  - `cred::fetch_runs_on_a_worker_thread_not_the_callers`.
  - `cred::a_credential_changed_during_the_fetch_is_not_released`.

### F17 (partly) · minor
- The Test says "OK, a secret was received", with no length (DES-005 §8.1); `TestReport` no longer has `chars`.
- A missing database is reported by file name, not full path.
- A failed `--version` maps to `Problem::Exit`, never "locked".
- Not done: `-q` / `--` for keepassxc-cli **[verify]** and the record-size message.

## Deferred (outside this round), with reasons
| # | Reason |
|---|---|
| F3 `SecretInput` | A new text-input widget with in-place zeroizing editing, no `text_for_range`, no IME and macOS secure input. It is a UI-infrastructure task of its own and is required before the in-pane prompt. Today the KeePassXC Test field is still the general `TextInput` (masked, wiped on take, copies remain as Fable describes). |
| F7 Windows lookup | Moot while Windows is disabled (F12); the known-folder API is needed before enabling it. |
| F11 descriptor inheritance | Needs a test from inside the desktop app process. Rust's own descriptors are `CLOEXEC`; alacritty's PTY descriptors are not checked yet. |
| F18 prompt design | The prompt now names the receiving program ("sent only to …/keepassxc-cli"), and an empty Test field says "Enter the database password to test". Broker cancel, the batching rule and key files remain with the in-pane prompt. |
| F20 | The stored → external update UI isn't built; persisting the rejected flag and 1Password item ids are P1. |
| F25 | The runner now wakes every 50 ms (not 5 ms) during a fetch and never while idle. A condition-variable watchdog isn't worth it at that rate. |
| F27, F28 | The Cancel text says the request was abandoned. A per-session time budget comes with the connect wiring. |

## Verification
- **Local runs:**
  - `cargo nextest run -p myxterm-vault`: 67 passed.
  - `myxterm-terminal` env test: passed.
  - clippy `-D warnings` for `myxterm-vault` on aarch64-apple-darwin, x86_64-pc-windows-msvc and x86_64-unknown-linux-gnu: clean.
  - Full gate before commit: see the commit.
- **Not verified:**
  - Real `op`, `bw` and `keepassxc-cli`: none is installed on the dev Mac, and the owner's vaults are never touched.
  - Linux and Windows at runtime.
  - `bw status` output and `op` behaviour from a GUI parent.
