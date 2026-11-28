# Vault KDF and payload timings (VAULT-002)

**Probe:** `cargo run --profile fast -p vault-kdf` (`benchmarks/vault-kdf`). It times `kdf_probe`, which is the vault
format's own derivation path: allocate the Argon2 block buffer, fill it, run Argon2id (v0x13, p = 1), wipe the buffer
and free it. One warm-up, then 5 runs per row; median / min / max. The second table times decrypting and sealing a
payload with an unlocked vault (no KDF): what each credential release and each save will cost.

**Host:** MacBook Pro M1 Pro, macOS 26.6, `fast` profile (optimised, no LTO), load average 4–5.7 (other work running). Two runs on 2026-11-28; both are shown because the difference is the noise.

## Argon2id, one derivation

| m | t | run 1 median (min–max) ms | run 2 median (min–max) ms |
|---|---|---|---|
| 64 MiB | 3 | 119 (116–123) | 116 (107–117) |
| 64 MiB | 4 | 150 (148–153) | 146 (144–151) |
| 64 MiB | 5 | 200 (185–234) | 182 (179–188) |
| 64 MiB | 6 | 221 (217–226) | 220 (213–228) |
| 64 MiB | 7 | 260 (257–274) | 253 (247–261) |
| 64 MiB | 8 | 296 (287–309) | 289 (286–294) |
| 64 MiB | 9 | 336 (329–347) | 333 (314–468) |
| 64 MiB | 10 | 377 (364–548) | 365 (357–396) |
| 256 MiB | 3 | 510 (507–547) | 485 (481–559) |
| 256 MiB | 4 | 662 (648–682) | 653 (636–685) |
| 256 MiB | 5 | 844 (809–1051) | 840 (807–1057) |
| 256 MiB | 6 | 974 (951–1001) | 955 (944–1005) |
| 256 MiB | 7 | 1124 (1109–1155) | 1115 (1102–1141) |
| 256 MiB | 8 | 1282 (1264–1298) | 1505 (1298–1806) |
| 256 MiB | 9 | 1425 (1405–1430) | 1444 (1396–1738) |
| 256 MiB | 10 | 1645 (1548–2135) | 1588 (1556–1801) |

- Cost per pass: about 37 ms at 64 MiB and about 155 ms at 256 MiB, plus a fixed part (allocation, zero fill and the
  final wipe) of roughly 8 ms and 25–35 ms.
- **Calibration result on this Mac** (raise t from 3 until ≥ 500 ms, cap 10): m = 256 MiB → **t = 3 or 4** (t = 3 sits
  right at the 500 ms target: 510 ms in run 1, 485 ms in run 2); m = 64 MiB → **t = 10** (the cap; still only ~370 ms).
- So the proposed default (256 MiB, t = 3, p = 1) unlocks in about 0.5 s on the dev Mac, and the low-memory default
  (64 MiB) reaches only ~0.37 s even at the t = 10 cap. That is acceptable for machines with < 4 GiB RAM, where the
  memory cost is the point; it is not raised further.

## Payload with an unlocked vault (no KDF)

| Payload | read (decrypt) median | seal median |
|---|---|---|
| 64 KiB | 0.10 ms | 0.10 ms |
| 1 MiB | 1.45–1.50 ms | 1.47–1.51 ms |
| 4 MiB | 5.96–5.99 ms | 5.99–6.10 ms |

A vault with 10,000 credentials is a few MB, so "decrypt the whole table on every release, take one record, wipe" costs
a few milliseconds; it must still run off the UI thread (one 120 Hz frame is 8.3 ms).

## Status

- macOS (M1 Pro): **measured** (above).
- Windows, Linux: **not measured.** CI prints a quick run (`-- --quick`, m = 64 and 256 MiB at t = 3) on the Linux and
  Windows runners as a non-gating step; shared runners are noisy, so those logs are indications, not budget numbers.
- The defaults stay **proposed** until the Windows and Linux numbers are recorded here.
