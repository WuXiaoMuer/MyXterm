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

## Open owner decisions (carried)
1. Approve/amend PERFORMANCE_BUDGET.md · 2. ~~License~~ **Apache-2.0 decided** · 3. Screen-reader scope in v1.0 ·
4. Update checks: ask on first run (adopted) vs default on · 5. Release signing: offline (recommended) vs isolated CI ·
6. Repo public earlier (free CI) vs stay private until v1.0 · 7. Trademark search/filing for "MyXterm" before public launch (NAME_CHECK.md).
