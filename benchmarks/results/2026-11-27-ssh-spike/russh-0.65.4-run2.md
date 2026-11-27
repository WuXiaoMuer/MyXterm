| Case | Result | Time | Detail |
|---|---|---|---|
| password auth + exec (modern) | PASS | 89 ms | exit Some(0), out "ok" |
| ed25519 public key (modern) | PASS | 45 ms | OpenSSH_10.0p2 Debian-7+deb13u4, OpenSSL 3.5.9 29 Sep 2026 · Linux 6.8.0-90-generic ·  |
| legacy-only server, default prefs (must FAIL) | PASS | 11 ms | refused as expected: No common Kex algorithm - ours: ["mlkem768x25519-sha256", "curve25519-sha256", "curve25519-sha256@libssh.org", "diffie-hellman-group-exchange-sha256", "diffie-hellman-group18-sha512", "diffie-hellman-group17-sha512", "diffie-hellman-group16-sha512", "diffie-hellman-group15-sha512", "diffie-hellman-group14-sha256"], theirs: ["diffie-hellman-group14-sha1", "diffie-hellman-group1-sha1", "ext-info-s", "kex-strict-s-v00@openssh.com"] |
| legacy-only server, explicit opt-in | PASS | 69 ms | ok-legacy |
| keyboard-interactive TOTP + password (kbdint) | PASS | 57 ms | prompts answered: "Verification code:"(echo=false) → "Password:"(echo=false) |
| OpenSSH user certificate (cert-only server) | PASS | 55 ms | ok-cert |
| jump host: bastion → direct-tcpip → target | PASS | 80 ms | ok via jump from c96e317eed17 |
| no SFTP subsystem: SFTP fails, shell keeps working (REG-017) | PASS | 5053 ms | SFTP init timed out (5 s); shell on same connection: shell-ok (exit Some(0)) |
| SFTP download 64 MiB, LAN (OpenSSH sftp: 0.46 s) | PASS | 291 ms | 67108864 bytes in 0.25 s = 271.8 MB/s |
| SFTP download 64 MiB, +50 ms (OpenSSH sftp: 3.28 s) | PASS | 4655 ms | 67108864 bytes in 4.11 s = 16.3 MB/s |
| flood: 256 MiB over one exec channel (throughput, RSS growth) | PASS | 1004 ms | 256 MiB in 0.95 s = 282 MB/s; RSS 10 → peak 11 MiB |
| shared transport (LAN): echo latency idle vs during SFTP bulk on SAME connection (ARCH-001 gate 5) | PASS | 6957 ms | idle p50 2.5 / p99 6.2 ms · during bulk p50 1.8 / p99 8.7 ms · bulk 290.2 MB/s |
| shared transport (+50 ms): echo latency idle vs during SFTP bulk on SAME connection (ARCH-001 gate 5) | PASS | 14404 ms | idle p50 54.8 / p99 108.7 ms · during bulk p50 56.0 / p99 210.4 ms · bulk 15.1 MB/s |
