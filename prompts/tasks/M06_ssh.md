# M06 — SSH engine

## T6.1 Transport & state machine  · Fable gate (SSH)
**Do** Common `Transport` trait (embedded lib + system-OpenSSH fallback per ADR). States: Created → Resolving → Connecting → VerifyingHost → Authenticating → Connected ⇄ Degraded → Disconnected → Reconnecting → Closing → Closed | Failed; transitions table + property tests.
IPv4/IPv6/happy-eyeballs, ports, timeouts, keepalive, compression, env vars, startup commands.
Diagnostics timeline: DNS, TCP, KEX, host-key, auth, PTY, shell, SFTP — duration + failure category (network/auth/protocol/server).
**Perf** Connect time to local fixture ≤ budget; SSH channel window sizes tuned (benchmark interactive + bulk).
**Gate** Fixture matrix from T2.4 passes in CI (Linux docker); diagnostics shown in UI.

## T6.2 Authentication & host identity
**Do** Password, public key (OpenSSH/PEM/PuTTY ppk import), encrypted keys, agent (ssh-agent, Pageant, Windows OpenSSH agent pipe, 1Password/Secretive sockets), keyboard-interactive, MFA/OTP, certificates, FIDO/sk keys where the lib supports it, GSSAPI where supported (else documented fallback to system OpenSSH).
Host keys: known_hosts read/write compatible, first-use fingerprint dialog, CHANGED-key hard stop, CA (@cert-authority), strict mode.
One prompt per credential per connection — reuse authenticated transport for SFTP/tunnels (REG-008).
Keys & secrets manager UI (Fable R2 §2b): keychain/vault status, SSH key + certificate manager, agent status (system, 1Password/Bitwarden, hardware keys),
"touch your security key" auth-card state, known-hosts manager (list, search, remove, pin, import).
Changed host key: Disconnect is the default; replace path needs ≥ 3 deliberate steps incl. typing the last 6 fingerprint chars (UI_SPEC §11).
**Gate** REG-007, REG-008 pass; no secret in logs (log-scan test); host-key floor test (Enter-replay can't replace a key).

## T6.3 Credential vault  · Fable gate (vault)
**Do** `keyring` abstraction: macOS Keychain, Windows Credential Manager/DPAPI, Linux Secret Service/KWallet; credential references (never secrets) in the DB; lock/inactivity lock; optional biometric unlock (Touch ID / Windows Hello) where available; explicit encrypted-file fallback only when the user opts in (Argon2id + XChaCha20-Poly1305 via audited crates) — never plaintext (REG-022).
**Gate** Threat-model section for the vault written; Fable security review recorded.

## T6.4 Jump hosts, proxies, OpenSSH config
**Do** ProxyJump chains, ProxyCommand (structured args), SOCKS5/HTTP CONNECT, multiplexing, agent forwarding (warn per host), X11 forwarding hooks for M10. OpenSSH config parser incl. Include, Match (subset, documented), wildcards, IdentityFile/IdentitiesOnly.
**Gate** Config parser fuzzed; 3-hop jump fixture works; config import shows unsupported directives instead of dropping them.

## T6.5 Reconnect & network changes
**Do** Detect sleep/wake, interface/VPN change (platform adapters); exponential backoff with cap; never replay commands; honest UI ("new shell, previous process lost" unless tmux/screen/mosh); one-click "attach to tmux on reconnect" option.
**Gate** REG-006, REG-015, REG-018 pass (simulated via netem + process kill); no infinite retry loops.
