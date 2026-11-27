# Development environment

Recorded by task T0.1 on 2026-11-27 from real command output. Update this file whenever the toolchain changes.

## Host
| Item | Value |
|---|---|
| Machine | MacBook Pro 14" (MacBookPro18,3), Apple **M1 Pro**: 8 CPU cores (6 performance + 2 efficiency), 14 GPU cores, Metal 4 |
| Display | Built-in Liquid Retina XDR 3024×1964, ProMotion (up to 120 Hz): usable for 60/120 Hz latency tests |
| RAM | 16 GB |
| Disk | 460 GiB volume, **≈ 50 GiB free** (watch it: Rust `target/` dirs, Docker images and VM disks fill it quickly) |
| OS | macOS 26.6.2 (25G83), Darwin 25.6.0, arm64 |
| Virtualization | Hypervisor.framework available (`kern.hv_support=1`); `lima` installed |

## Toolchain
| Tool | Version | Source |
|---|---|---|
| Xcode / CLT | Xcode 26.2 (17C52), Apple clang 17.0.0 | App Store |
| Rust | **rustc 1.100.0** stable, cargo 1.100.0, clippy 0.1.100, rustfmt 1.11.0 | `rustup` 1.29.3 (Homebrew) |
| Rust targets | `aarch64-apple-darwin` (host), `x86_64-apple-darwin` (smoke-built OK) | rustup |
| Rust components | clippy, rustfmt, llvm-tools-preview | rustup |
| cargo-nextest | 0.9.152 | Homebrew |
| cargo-deny | 0.20.2 | Homebrew |
| cargo-audit | 0.23.0 | Homebrew |
| cargo-llvm-cov | 0.9.1 | Homebrew |
| hyperfine | 2.0.0 | Homebrew |
| just | 1.59.0 | Homebrew |
| cmake / ninja / pkgconf | 4.5.0 / 1.13.2 / 3.0.10 | Homebrew |
| Node / pnpm / npm | 26.13.1 / 9.15.4 / 11.20.0 | pre-installed |
| Python | 3.14.5 | pre-installed |
| git / gh | 2.50.1 / 2.92.0 | pre-installed |
| Docker CLI | 29.2.1, context **colima** (daemon **not running**; start with `colima start` before T2.4) | pre-installed |
| Homebrew | 7.0.14 | pre-installed |

PATH: `~/.zprofile` now prepends `$HOME/.cargo/bin` and `/opt/homebrew/opt/rustup/bin` (Homebrew's rustup is keg-only).

## Not installed yet (install when the task needs it)
`cargo-vet`, `cargo-fuzz` (+ nightly toolchain), `iai-callgrind` (Linux only), `cargo-bloat`, `cargo-pgo`, `gitleaks`, `protoc`, Playwright browsers, `tc`/netem (Linux containers only), Windows/Linux cross toolchains (CI builds those natively).

## Signing
- macOS code-signing identities: **none** (`security find-identity -v -p codesigning` → 0). An Apple Developer ID costs money (owner gate); unsigned builds until then.
- Windows Authenticode: none.
- Update-metadata signing key (minisign): not generated yet (owner gate, T4.4).

## What this machine can and cannot verify
| Platform | Local | How else |
|---|---|---|
| macOS arm64 | ✅ build, run, test, perf, VoiceOver | — |
| macOS x86_64 | ✅ build; run under Rosetta (functional only, never perf) | GitHub `macos-13` runner |
| Linux x64/arm64 | ⚠ containers/VMs via colima/lima (arm64 native, x64 emulated: functional only) | GitHub `ubuntu-*` runners |
| Windows x64/arm64 | ❌ | GitHub `windows-*` runners; a real PC or VM for manual/perf checks |
Perf numbers count only from native hardware (PERFORMANCE_BUDGET reference conditions). Never claim a platform was verified unless it actually ran there.
