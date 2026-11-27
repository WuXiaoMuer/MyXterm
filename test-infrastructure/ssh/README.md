# SSH test fixtures (T2.4)

Throwaway OpenSSH servers for integration tests and the SSH-stack spike. **Test-only**: ports bind to `127.0.0.1`.

| Service | Port | Purpose |
|---|---|---|
| modern | 2201 | current OpenSSH defaults, password + public key, SFTP |
| legacy | 2202 | adds legacy algorithms (DH group1/14-sha1, ssh-rsa, CBC, hmac-sha1): clients must opt in |
| kbdint | 2203 | keyboard-interactive only: TOTP (PAM google-authenticator) then password |
| nosftp | 2204 | no SFTP subsystem (REG-017) |
| cert | 2205 | user certificates signed by the fixture CA only |
| bastion | 2206 | jump host; reaches `target` on an internal network |
| target | — | only reachable through `bastion` (`target:22`) |
| slow | 2207 | like modern, with 50 ms added latency (netem) |

Fixture credentials (public on purpose, never reuse anywhere): users `tester` / `tester-password` and `mfa` / `mfa-password`,
TOTP secret `JBSWY3DPEHPK3PXP`. Client keys and the user CA are generated locally into `.generated/` (git-ignored) by
`cargo xtask ssh-fixtures keys`; `up` and `down` start and stop the containers.
