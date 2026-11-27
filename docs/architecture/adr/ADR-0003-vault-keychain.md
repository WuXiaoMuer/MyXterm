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
