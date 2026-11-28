# Access status

Checked 2026-11-27 (T0.1). No tokens or secrets recorded here, ever.

| Capability | Status | Evidence / notes |
|---|---|---|
| GitHub CLI auth | ✅ account `adramelech` (active), scopes `repo`, `workflow`, `gist`, `read:org`, `admin:public_key` | `gh auth status`; second account `adramelech2020` present but unused |
| Repository | ✅ `adramelech/MyXterm`, **private**, default branch `main`, admin rights | `gh api repos/adramelech/MyXterm` |
| GitHub Actions | ✅ enabled, all actions allowed | `gh api …/actions/permissions` |
| Actions cost (private repo) | ⚠ **owner awareness needed.** As far as I know (verify on GitHub's billing page), private repos on the Free plan get ~2,000 included minutes/month, with macOS minutes counting ×10 and Windows ×2; public repos get standard runners free. A 3-OS matrix on every PR would exhaust that quickly. Plan: keep CI lean while private (macOS jobs only on `main`/labels), or make the repo public earlier (owner decision). | T4.2 |
| Fable reviewer | ✅ working: `claude-fable-5-2` via the Agent tool; 4 real reviews delivered (PERF-001, DES-001 R1–R2, DES-002, DES-003) | `docs/reviews/FABLE_COLLABORATION.md` |
| Website domain | ✅ **myxterm.org registered** 2026-11-27 (registrar IONOS SE, expires **2027-11-27**: enable auto-renew); DNS resolves (IONOS name servers, A 74.208.236.146, likely a parking page) | `whois`, `dig`. Hosting for `latest.json` and the site: later |
| Docker / containers | ⚠ CLI present, colima context **not running** | needed from T2.4 (`colima start`) |
| Windows test machine | ❌ none | CI runners only; manual Windows checks need a PC/VM |
| Linux desktop (Wayland/X11, GPU) | ❌ none native | CI + VMs (functional only) |
| Apple Developer ID / notarization | ❌ (paid; owner gate) | unsigned builds documented |
| Windows code-signing cert | ❌ (paid; owner gate) | SmartScreen notes in docs |
| Update signing key (minisign root + release) | ❌ not generated (owner gate) | T4.4 |
| Perf lab hardware | ❌ (optional; costs money) | PERFORMANCE_BUDGET open decision 4 |
| MobaXterm for UX comparison | ⚠ needs Windows. The free **Home Edition** (no payment) is enough for workflow comparisons; check its license terms before *publishing* comparative numbers | T3.4 |

## Decisions
On 2026-11-27 the owner said: *"do not ask me anything, start and do all what needed in the best way"*. Under that grant, Claude took the
recommended option for each open decision. The owner can reverse any of these at any time.

| # | Decision | Resolution | By |
|---|---|---|---|
| 1 | Performance budget | **Approved as proposed** (PERFORMANCE_BUDGET.md); measured baselines after M02 may adjust targets by ADR | Claude (autonomy grant) |
| 2 | License | **Apache-2.0** | Owner |
| 3 | Screen-reader scope | **Reopened by ARCH-001:** decided after bake-off gate 3. If only one platform passes, **Windows (NVDA) first**, since MobaXterm migrants are Windows users. Design: accessible buffer view + coalesced announcements | Claude (autonomy grant) + Fable |
| 4 | Update checks | **Ask on first run**; undecided = no network calls | Claude (autonomy grant, Fable DES-002) |
| 5 | Release signing | **Offline signing of `latest.json` by the owner** (one step per release); isolated-CI fallback documented | Claude (autonomy grant); needs owner action at first release |
| 6 | Repo visibility | **Stays private** until the owner chooses to publish (publishing is never done autonomously). CI stays lean meanwhile: Linux on every PR, macOS/Windows on `main` and labelled PRs | Claude (autonomy grant) |
| 7 | Trademark | **Deferred to T13.4**; mitigations in NAME_CHECK.md apply now | Claude (autonomy grant) |
| 8 | About wording | "Free and open source forever" | Owner |
| 9 | Palette shortcut / concept method | Ctrl+Shift+K; three configurations of one skeleton | Owner |
| 10 | Hosts start screen (DES-004) | **Pinned Hosts tab is the start screen**; cards use kind icons, not coloured initials (Fable §1.5); demo inventory (`MYXTERM_DEMO=1`, RFC 5737 addresses) for all screenshots | Claude (autonomy grant) + Fable |
| 11 | Lab testing scope | Only **key-based** access from the dev Mac. Lab passwords are not used by Claude (no password entry into tools, never stored in the repo or memory). No lab device configuration changes | Claude (autonomy grant) |
| 12 | cargo-deny vs GPUI (ADR-0002) | Allow exactly the Zed git sources GPUI pins (zed, font-kit, oo7); internal path deps are not wildcards; `unmaintained = "workspace"` (vulnerabilities/unsound/yanked still fail for all crates; transitive unmaintained notices via GPUI reviewed at each re-pin) | Claude (autonomy grant) |
| 13 | Cross-platform conventions | All OS differences live in `apps/desktop/src/platform.rs`. Shortcuts: ⌘ on macOS, **Ctrl+Shift** on Windows/Linux (plain Ctrl+letter belongs to the shell; matches Windows Terminal / GNOME Terminal), Alt+1…9 for tabs, Shift+Insert / Ctrl+Insert clipboard; local shell = `$SHELL -l` on Unix, PowerShell 7 → Windows PowerShell → `%COMSPEC%` on Windows; ssh = System32\\OpenSSH on Windows | Claude (autonomy grant; owner: "do not forget about windows and linux") |
| 14 | CI matrix vs private-repo minutes | `ci.yml` (Linux, every PR): fmt, clippy, every test, fast-profile app build + `--version` smoke. `ci-desktop.yml` (main, `ci/**`, `full-ci` label, manual): **macOS arm64** full gate + `MyXterm.app`; **Windows** clippy for all crates, tests for all but the GPUI app (platform-neutral logic, covered on Linux + macOS), app build + smoke. Unsigned 7-day artifacts. Fat-LTO builds only in `release-build.yml` (manual/tags). Linux app enables GPUI `wayland` + `x11`, so deny.toml also allows the wgpu and xim-rs git revisions GPUI pins | Claude (autonomy grant) |
| 15 | CI billing block (2026-11-28) | **Owner: make the repo public** (free Actions minutes). The owner flips visibility; Claude never does. Pre-public audit below | Owner |
| 16 | Brand mark (Fable PREMIUM_R2 S4) | Claude drafts three SVG options (`docs/design/logo/`); nothing ships until the owner picks one | Owner |
| 17 | Next feature after the UI polish | **FTP/FTPS** in the two-panel Commander (FTP_COMMANDER_R1), then the standalone SFTP session kind | Owner |
| 18 | VNC lab target | Owner named a lab VNC display (address kept out of the repo). Verified 2026-11-28: MyXterm VNC session → Screen Sharing password prompt. Claude never types the VNC password; the owner signs in | Owner |

## Pending owner actions (Claude can't do these: they cost money, publish, or need the owner's hands)
- **2026-11-28: GitHub Actions stopped starting jobs** on `adramelech/MyXterm` (all workflows, from commit 8cda239 on):
  "The job was not started because recent account payments have failed or your spending limit needs to be
  increased" (Settings → Billing & plans). Private-repo minutes cost money, so this is the owner's call: fix the
  payment / raise the spending limit, or make the repo public (free minutes; also the owner's decision). Until then
  CI (Windows/Linux builds, cargo-deny, gitleaks in CI) doesn't run; the local `scripts/gate.sh` (macOS build, tests,
  clippy, fmt, cargo-deny, gitleaks) keeps passing and is run before every commit.
- Generate and hold the update-signing root and release keys (needed at T4.4 / first release).
- **Make the repository public** (owner chose this on 2026-11-28 to unblock CI): GitHub → Settings → General → Danger Zone →
  Change visibility. Pre-public audit (Claude, 2026-11-28, all 119 commits): gitleaks finds no leaks; no private key blocks
  outside build output; no lab addresses (Tailscale 100.64/10), lab host names or tailnet names anywhere in history;
  author identity is the GitHub noreply address. One privacy nit: the build output in `174c603` (see the history-rewrite
  item below) contains absolute paths with the macOS account name (`/Users/<name>/…`). Harmless, but visible once public;
  rewrite history first if that matters.
- Optional purchases: Apple Developer ID, Windows code-signing certificate, perf-lab machines, trademark search/filing.
- Provide a Windows machine or VM (for manual Windows checks and MobaXterm Home Edition comparisons) when available.
- Keep myxterm.org auto-renew on (expires 2027-11-27).
- Optional: approve a one-time history rewrite (force-push) to drop ~400 MB of build artifacts accidentally committed in `174c603` and untracked in `115296d`. Not a security problem (dependency test data, no project secrets): repo size, plus local paths with the macOS account name. Without approval, it stays.
- Optional: open Ghostty.app once by hand (Gatekeeper first-launch check), so its baseline can run.

## Home lab (owner, 2026-11-27)
The owner has a home lab with **Linux and Windows machines**. Planned use: (1) self-hosted GitHub Actions runners (labels `lab-linux`, `lab-windows`) for
the perf gates that hosted runners can't measure (real GPU, latency, cold start, idle power); private repo, so no fork-PR exposure; (2) SSH access from the
dev Mac for interactive testing (Windows: built-in OpenSSH Server). Details (hostnames, OS versions, GPUs, access method) to be provided by the owner.
Credentials are never pasted into chat: key-based SSH or runner registration done by the owner.

**2026-11-27 update:** the owner shared lab access details (topology, VMs, rules) in chat. They are kept **out of this repo** (no lab addresses or names
here). What works from the dev Mac today: the lab is reachable over Tailscale; the KVM lab host accepts the dev Mac's SSH key; the Linux VMs (monitoring,
database) do **not** yet accept the dev Mac's key. First real-host result: `crates/files/tests/lab.rs` (opt-in, target from `MYXTERM_LAB_SFTP`) passed:
master 92 ms, SFTP ready 62 ms, 1 MiB upload 52 ms / download 37 ms, byte-exact, remote file removed.
**Later on 2026-11-27:** the Linux lab VMs (monitoring, database) now accept the dev Mac's key. `lab.rs` passed on both (SFTP ready ~195 ms, 1 MiB
up 63–76 ms / down 37–50 ms, byte-exact), and a jump-host hop (`-J` via the monitoring VM) works. Network devices are not yet key-enabled (optional).
