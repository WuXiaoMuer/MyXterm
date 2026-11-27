# ADR-0003: Vault: OS secret stores on macOS, Windows and Linux; credentials index; askpass adapter

Status: **Accepted for P0** · 2026-11-27 · Fable review: DES-005 (`docs/design/fable/VAULT_SESSION_EDITOR_R1.md`)

## Decision
- New crate `crates/vault` (`myxterm-vault`, `#![forbid(unsafe_code)]`). It has a `SecretStore` trait with one real backend per OS and **no file fallback anywhere**.
- The service name is `org.myxterm.MyXterm` for release builds. Debug builds and runs with `MYXTERM_DEV_KEYCHAIN=1` use `org.myxterm.MyXterm.dev`, so development never touches real items.
- Backends:

  | OS | Type | Crate | Item layout |
  |---|---|---|---|
  | macOS | `KeychainStore` | `security-framework` | Generic password. Service = the service name; account = the opaque credential id; label `MyXterm credential <id>` (no hostnames). Explicitly **non-synchronizable** (no iCloud Keychain). |
  | Windows | `CredentialManagerStore` | `windows-native-keyring-store` + `keyring-core` | `CRED_TYPE_GENERIC`, target `org.myxterm.MyXterm/<id>`, `CRED_PERSIST_LOCAL_MACHINE` (this user on this machine; never `ENTERPRISE`/roaming). |
  | Linux | `SecretServiceStore` | `secret-service` (blocking API, pure-Rust zbus, DH-encrypted session) | Collection `default`; attributes `{application: <service>, id}`; label `MyXterm credential <id>`. No provider, no session bus, or no default collection gives `Error::Unavailable`: the UI explains it, and nothing is written to a file. |
  | Other OSes | `Unsupported` | none | Always fails with a clear error. |

  `MemoryStore` is for tests.
- **The stored item is authoritative (DES-005 B1).**
  - Its value is a small versioned binary record: `MXK\x01 | kind | username | hosts | secret`. Release decisions read the scope from it.
  - `credentials.toml` is a non-authoritative index (id, label, kind, presence flag) for drawing lists without touching the store. It has `deny_unknown_fields`, so a hand-added `hosts`/`username`/`password` field is an error.
  - Records are capped at 2560 bytes on every OS (the Windows `CRED_MAX_CREDENTIAL_BLOB_SIZE`). The secret is capped at 1024 bytes.
- **Askpass is an adapter, not the broker (DES-005 B2–B4, §2.3). It is Unix only.**
  - The socket sits in the 0700 control directory and the token is 256 bits.
  - The secret is released at most once per connection. A repeated prompt is reported as `Rejected` and is never resent.
  - The peer is checked by uid and pid (`getpeereid` + `LOCAL_PEERPID` on macOS, `SO_PEERCRED` on Linux) and by parent pid, which must equal the pane's `ssh`.
  - Only the exact `user@host's password:` prompt is answered.
  - `SSH_ASKPASS_REQUIRE=force` must not be enabled until the broker handles every prompt kind.
  - On Windows, stored passwords reach SSH only through the native SSH engine (M06). Windows OpenSSH has no ControlMaster, and the peer checks are Unix-specific.
- Dependencies. All licenses are already on the `deny.toml` allow-list, so `deny.toml` is unchanged.

  | Crate | Version | Platform | License |
  |---|---|---|---|
  | `security-framework` | 3.7 | macOS | MIT OR Apache-2.0 |
  | `windows-native-keyring-store` | 1.1, default features off (no regex search) | Windows | MIT OR Apache-2.0 |
  | `keyring-core` | 1.1 | Windows | MIT OR Apache-2.0 |
  | `secret-service` | 6.0, `crypto-rust` | Linux | MIT OR Apache-2.0 |
  | `nix` | 0.31 | Unix | MIT |
  | `subtle` | 2.6 | Unix | BSD-3-Clause |
  | `zeroize` | 1.9 | all | Apache-2.0 OR MIT |
  | `getrandom` | 0.3 | all | MIT OR Apache-2.0 |

  `secret-service` 6 brings zbus 6, which is already in the graph through GPUI's Linux notifications (`notify-rust`). The Windows store wraps `CredWriteW`/`CredReadW`/`CredDeleteW` via `windows-sys`, so our crate needs no `unsafe`.

## Alternatives considered
- **The `keyring` umbrella crate (v3/v4).** It's the same family as the Windows and Linux store crates we use, but it doesn't fit as the top-level dependency:
  - On macOS it doesn't let us set non-synchronizable or the label we want, so `security-framework` stays there.
  - Its Windows default persistence is `Enterprise` (roaming); we need `Local`, which the store crate takes as a modifier.
  - Its default feature set pulls in every store (keyutils, D-Bus, sample/db stores).

  So we depend on the per-OS store crates directly, behind our own trait.
- **Hand-written Win32 (`windows-sys` `CredWriteW` etc.).** This would need `unsafe` pointer and UTF-16 plumbing in our crate, which breaks `forbid(unsafe_code)` and duplicates the store crate.
- **`oo7` for Linux.** It's pure Rust and well maintained. But its high-level `Keyring` picks an *encrypted file* backend inside Flatpak, which is a file fallback we don't want implicitly. The GPUI copy is a git fork. And it's async-only. `secret-service` has a blocking API and no file mode.
- **`dbus-secret-service` (libdbus).** It links the system libdbus C library, and every `-sys` crate needs a manual review. zbus is pure Rust.
- **Security.framework via `objc2`/`objc2-security`.** The item APIs are C (`SecItem*`), so this needs `unsafe` CFDictionary plumbing in our crate.
- **`rustix` instead of `nix` for peer credentials.** Its license is fine, but rustix 1.1 exposes `SO_PEERCRED` only on Linux. It has no `getpeereid` or `LOCAL_PEERPID` for macOS.
- **Parent pid via `sysctl(KERN_PROC_PID)` / `proc_pidinfo`.** These need `unsafe` or the bindgen-built `libproc`. We use `/bin/ps -o ppid= -p <pid>` instead: structured args, a SIP-protected absolute path, an empty environment, a few milliseconds per prompt. On Linux we read `/proc/<pid>/stat`. The peer helper is blocked on the socket during the lookup, so its pid can't be reused.

## Verification status
- macOS: unit tests pass, and the opt-in real-store tests (`MYXTERM_TEST_KEYCHAIN=1`) pass on the dev Mac (2026-11-27). No access prompt appeared, and no item was left behind.
- Windows and Linux: `cargo check -p myxterm-vault --all-targets` for `x86_64-pc-windows-msvc` and `x86_64-unknown-linux-gnu` is clean locally. **Neither has run.**
  - CI must run the unit tests on both.
  - CI should also run the opt-in real-store test: Windows runners have Credential Manager; Linux needs `gnome-keyring` plus a D-Bus session (`dbus-run-session`) and an unlocked default collection.

## Known gaps (tracked)
- No `userPresence` ACL on macOS. It needs the data-protection keychain, which needs an entitlement, which needs a real signing identity (DES-005 B5; Developer ID is a pending owner action). `require_presence` is an app-level LocalAuthentication gate that is not implemented yet. Windows Hello and Linux equivalents: not started.
- Ad-hoc-signed macOS builds: the item ACL is tied to the binary, so a rebuild or update may prompt once per item (**[verify]**).
- Credential Manager and Secret Service protect per user, not per app (DES-005 §4.8). This is the argument for VAULT-002.
- Askpass:
  - The peer's executable path is not checked (DES-005 §2.3 step 3).
  - The app-side checks are not wired yet: the `ssh -G` pre-flight, `ssh -V` ≥ 8.5, `StrictHostKeyChecking=ask` and `PreferredAuthentications`.
  - No integration test against real OpenSSH yet.

## Consequences
Secrets and their scope never touch a file on any OS. Editing `sessions.toml` or `credentials.toml` can't redirect a stored password to another host. `CredentialStore` and askpass are independent of the backend.

## Addendum (2026-11-27): external password managers as credential sources (VAULT-102)

Status: **Accepted for P0**, partial. Code: `crates/vault/src/external.rs`.

### Decision
- A named credential may name an `ExternalRef` instead of holding a secret: 1Password (`op://vault/item[/section]/field`), Bitwarden (item UUID, password field only) or KeePassXC (absolute path to an existing `.kdbx`, entry path).
- The reference is stored in the keychain record next to the scope (record format `MXK\x02`; credentials without a source keep `MXK\x01`, so older builds still read them). `credentials.toml` only gets `provider = "…"` as a display hint. If the hint and the record disagree, nothing is released.
- `release_for_host` checks the rejected mark and the scope first. Only then does it run the provider. The fetched value is checked like a stored secret (1–1024 bytes). It lives only in a `Secret` and is never cached. A provider failure is an error; there is no fallback secret.
- The vendor CLI is the integration point, read-only. `op read --no-newline <ref>`, `bw get password <id> --nointeraction`, `keepassxc-cli show -s -a password <db> <entry>`. Each value is one argv element; no shell anywhere.
- MyXterm never handles a provider's master password:
  - 1Password unlocks through its desktop app (app integration, Touch ID / Windows Hello).
  - Bitwarden works only with a `BW_SESSION` the user created with `bw unlock`; without one the fetch fails with `Locked` before the CLI runs.
  - KeePassXC's database password comes from the caller's one-time masked prompt and is written to the child's stdin, then wiped. It is never in argv or the environment.

### Threat model
| Threat | Mitigation |
|---|---|
| **PATH hijack**: a planted `op` earlier in `PATH` receives the reference and returns an attacker-chosen "password" (or, for KeePassXC, receives the database password). | The vendors' standard install directories (macOS `/opt/homebrew/bin`, `/usr/local/bin`, the KeePassXC app bundle; Linux `/usr/bin`, `/usr/local/bin`, `/snap/bin`; Windows Program Files, Chocolatey, WinGet links, Scoop shims) are searched **before** `PATH`. Relative and empty `PATH` entries are skipped. World-writable or non-executable files are rejected. On Windows only `.exe` is accepted (a `.cmd`/`.bat` would run through `cmd.exe`). The first match is pinned for the process. Test shows the resolved path (symlinks followed) and the version, so a surprise is visible. |
| **The CLI itself is malicious or compromised.** | Out of scope: the user installed it and trusts it with the vault already. We only bound the damage. It can't receive more than the reference (and, for KeePassXC, the database password the user typed for it), and it can't make us send the secret to a host outside the scope, because the scope is checked before the CLI runs. |
| **Environment injection** (`NODE_OPTIONS` into the Node-based `bw`, `LD_PRELOAD`, `DYLD_*`), or our own variables leaking. | `env_clear` plus an allowlist (home, locale, temp, XDG, proxy, CA bundle, Windows profile paths) plus `OP_*` for 1Password and `BITWARDENCLI_*` for Bitwarden. `BW_SESSION` is added explicitly, for `bw` only. |
| **stdout handling**: the secret leaks into logs, or a huge output is mistaken for a password. | stdout goes into a zeroizing, pre-sized buffer, capped at 4 KiB (more is rejected and the process group killed), with exactly one trailing newline trimmed. It is never logged. On a failed run it is dropped and redacted from stderr. |
| **stderr as an injection channel** (terminal escapes, bidi tricks, a huge message, or a CLI echoing the typed password). | stderr is untrusted: at most 16 KiB kept, typed secrets redacted, control and bidi characters replaced, whitespace collapsed, at most 300 characters in a message. It only shapes the hint ("locked", "not signed in"); it never drives a decision. |
| **A hung CLI or a waiting biometric prompt.** | Every fetch has a timeout (60 s; 10 s for `--version`) and a cancel flag. On Unix the child gets its own process group and the whole group is killed (no orphaned helpers). On Windows only the direct child is killed. |
| **Reference tampering** in `credentials.toml`. | The reference isn't in the file; editing the hint gives `Inconsistent`. |

### Alternatives considered
- **Vendor SDKs / Connect servers** (1Password SDK, Bitwarden SDK, KeePass file parsing in-process): more code with secrets in our process, new crypto dependencies, and for KeePass we would hold the database password and decrypt the whole file. The CLIs keep each vendor's own unlock UX (biometrics, sessions).
- **Re-resolving the executable on every fetch**: picks up updates, but lets a later `PATH` change swap the binary. We pin per process and re-resolve only if the pinned file is gone.
- **Caching the fetched secret for a session**: fewer prompts, but it contradicts "fetched only at release" and DES-005 §9.3. The presence check may be cached later; the secret is not.

### Verification status and gaps
- Unit tests for reference validation, argv, the environment allowlist, sanitizing and record v2. Fake-CLI tests (Unix `/bin/sh` scripts) for stdout capture, the 4 KiB cap, timeout with process-group kill, cancel, exit mapping, stderr sanitizing, Bitwarden session handling and the KeePassXC stdin pipe. Canary secrets are asserted absent from `Debug`, `Display` and errors.
- **Not verified:** the real `op`, `bw` and `keepassxc-cli` (none is installed on the dev Mac, and the owner's real vaults are never touched); Windows and Linux at runtime (cross-`cargo check` only); the CLIs' stderr wording that the Locked hints match.
- **Not done:** the broker's in-pane KeePassXC prompt at connect (only the Test field exists), Bitwarden TOTP, editing an existing credential's source in the UI, and wiring release into connect (shared with VAULT-101).
