# Fable collaboration log

Fable = `claude-fable-5-2`, run as a Claude Code subagent (Agent tool, `model: "fable"`), independent reviewer.
Fable files are authored by Fable and never edited by Claude. Claude's assessments live here and in the spec/budget files.

## How to request a review
1. **Prepare** a Claude-side record from [`TEMPLATE.md`](TEMPLATE.md) in `docs/reviews/<area>/` with: problem, constraints, existing implementation,
   your proposal, ≥ 1 alternative, security/perf/cross-platform implications, test strategy, and specific questions.
2. **Invoke** Fable from Claude Code with the Agent tool: `model: "fable"`, `subagent_type: "general-purpose"`. For a follow-up round on the same
   topic, resume the same agent with SendMessage so it keeps its context. Run it in the background when other work can proceed.
3. **Brief** it with: the record (or its contents), the files to read, the exact output path for its response (`docs/design/fable/…` for design,
   `docs/reviews/<area>/FABLE_<ID>_R<n>.md` otherwise), the required header (`Review ID / Author: Fable (claude-fable-5-2 subagent) / Date / Round`),
   "write only that file", and a short reply budget. Ask for criticism, missing requirements, risks, alternatives and recommended tests: not approval.
   Give it raw evidence (numbers, screenshots), not your conclusion, when you want an unanchored read.
4. **Assess**: read Fable's file, then write the Claude assessment and agreed decision in the record and add a row below.
   Disagreement → evidence (prototype, benchmark, test); max 2 rounds; then decide and record why.
5. **Owner gates** (money, publishing, irreversible actions, production access) are never decided by either agent.

**Never send** secrets, private keys, tokens, real hostnames/IPs, customer data or real terminal output to any reviewer; use synthetic fixtures.
**Never** write, edit, summarize-as-quote or invent Fable text: if Fable is unavailable, mark the review "pending" and continue reversible work.

| Review ID | Date | Milestone | Topic | Rounds | Fable files | Decision record | Status |
|---|---|---|---|---|---|---|---|
| PERF-001 | 2026-11-27 | M02 prep | Architecture ranking, performance budget, hot paths, perf CI | 1 | `performance/FABLE_PERF_REVIEW_R1.md` | `../performance/PERFORMANCE_BUDGET.md` § "Claude assessment" | Agreed; budget **awaiting owner approval**; stack decided only by M02 bake-off |
| ARCH-001 | 2026-11-27 | M01 T1.5 | Requirements freeze: scope, blockers, bake-off design, 11 design-research items | 1 | `architecture/FABLE_ARCH-001_R1.md` | `architecture/ARCH-001_requirements_freeze.md`, `../REQUIREMENTS.md` §6–8 | Adopted in full |
| DES-004 | 2026-11-27 | v0.3 polish | Visual polish: Hosts home, icon set, chrome, planes, band, plates, keycaps | 1 | `../design/fable/VISUAL_POLISH_R1.md` | `DES-004_assessment.md` | Top 1–8 adopted in v0.3; 9–10 partly (demo mode done; Files dock, terminal scheme open) |
| DES-005 | 2026-11-27 | v0.3 sessions | Vault (keychain, askpass, named credentials) + session editor | 1 | `../design/fable/VAULT_SESSION_EDITOR_R1.md` | `DES-005_assessment.md` | Vault blockers B1–B5 accepted; editor: environment-in-Basic adopted, modal kept over inspector (owner's MobaXterm-structure request) pending a prototype |
| UI-R2 | 2026-11-27 | v0.4 screens | Palette, toolbar, split/multi-input, editor, credentials, tunnels, network tools, close guard | 1 | `../design/fable/UI_REVIEW_R2.md` (appended section) | `UI_R2_assessment.md` | 3 blockers fixed and verified in the app; next-10 list adopted |
| SSH-R1 | 2026-11-27 | native SSH engine | Security review of crates/ssh | 1 | `ssh/SSH_ENGINE_R1.md` | `ssh/SSH_ENGINE_R1_response.md` | B1-B4 fixed with tests; forwards stay on OpenSSH runner (ADR-0005) |
| VAULT-102-R1 | 2026-11-27 | external password managers | 1Password / Bitwarden / KeePassXC CLI providers | 1 | `vault/VAULT_102_R1.md` | `vault/VAULT_102_R1_response.md` (pending) | Not safe to wire into sign-in (5 blockers). Decision: sign-in releases keychain-stored credentials only; external sources stay store-and-Test until F1–F5/F23 are fixed; a dedicated SecureInput replaces the masked TextInput for secrets (F3) |
| PTY-FILES-R1 | 2026-11-27 | PTY tap + Files integrity/ops | OSC 7 tap, verified transfers, conflicts, file ops | 1 | `terminal/PTY_TAP_AND_FILES_R1.md` | `terminal/PTY_TAP_AND_FILES_R1_response.md` (pending) | Tap sound (to move to a micro-crate for forbid(unsafe)); Files not release-ready: B1 temp-name collision, B2 fish quoting in Open terminal here, B3 PROD/chmod confirmations; fixes in progress. Benchmark conclusion narrowed to scanner-only |
| DES-003 | 2026-11-27 | M03 prep | Owner's 2027 UI/UX mandate vs agreed spec (12 conflicts) | 1 | `../design/fable/MANDATE_REVIEW_R1.md` | `../design/UI_SPEC.md` v1.1 §9, §14–20 | Agreed; **owner accepted C1 and C12 on 2026-11-27** |
| DES-002 | 2026-11-27 | M04 prep | Update system (consent, source, signing, apply, UI) + About screen | 1 | `../design/fable/UPDATE_REVIEW_R1.md` | `../architecture/UPDATE_SYSTEM.md` v1.0, M04 T4.4/T4.3 | Agreed; owner decides consent model, signing model, About wording |
| DES-001 | 2026-11-27 | M03 prep | Layout, all interface elements, tokens, keyboard, UX risks | 2 | `../design/fable/UI_REVIEW_R1.md`, `../design/fable/UI_REVIEW_R2.md` | `../design/UI_SPEC.md` v1.0 | Agreed; not user-tested |

## DES-001 resolution summary (Claude assessment)
| Point | Claude proposal | Fable final | Decision |
|---|---|---|---|
| Tiering | workspaces, ext-editor safe save, logging, key manager, special keys, highlighting → P0; serial, snippets, broadcast, Run-on-N → P1 | Conceded with conditions; **disputes serial at P1** | **Claude concedes serial → P0** (small, and console-cable work is day one for network engineers). Workspaces stay P0 (basic, cold tabs). Conditions adopted. |
| Local strip collapse | collapse allowed, auto re-expand on ssh/telnet/mosh/OSC 7 | Accept: opt-in only, reserved local colour, broad trigger list, no auto re-collapse, WSL excluded, disable where detection fails | Adopted as Fable stated |
| Session store | SQLite + linked TOML folders + read-only ssh_config | Satisfied with 6 rules (files are truth for linked subtrees, UUIDs, round-trip fidelity, no secrets, local overrides, TOML export in v1.0) | Adopted |
| Unified search binding | `Ctrl+Shift+G` | Conceded; also Go-to `Cmd+O` / `Ctrl+Shift+O` (`Cmd+P` alias) | Adopted |
| Policy file | P1, OS-native P2 | OK if lock state ships in v1.0 and loaded policy always visible | Adopted |
| Not conceded by Fable | broadcast never before Run-on-N; canary not user-disableable for PROD/destructive; loud logging failure; pass/fail a11y gate | — | All accepted by Claude; no open disagreement |

## Pending reviews (mandatory gates, see CLAUDE.md §6)
Requirements freeze (T1.5) · stack decision (T2.5) · terminal engine (T5.2) · SSH (T6.1) · vault (T6.3) · SFTP/transfer (T8.1) ·
UI round 3 with real screenshots (T3.2) · threat model (T13.1) · plugins (T12.3) · release readiness (T13.4).

## DES-002 resolution summary (Claude assessment)
Claude proposed default-ON checks with disclosure, a CI-held signing key, auto-download, a fetched notes URL, and `min_safe_version` as a field.
Fable rejected default-ON (no network call before consent), CI-held keys (sign offline; two-key root/release scheme), auto-download/install defaults,
remote notes rendering, any remote kill switch, mirror→public fallback, elevation/services, auto-rollback without a session snapshot, and a 1.0 beta selector.
**Claude accepts all of these**: each one reduces attack surface or trust risk at a small cost. The owner's "check every run" survives as "every launch checks if the last success is older than 6 h", once the user opts in.
About screen: accepted fully (tool tab, credit not policy-removable, three separate contact channels, exact copied version info, build fails without the license list).

## DES-003 resolution summary (Claude assessment)
All 12 Fable recommendations accepted. Where they depart from the owner's mandate text (**owner accepted C1 and C12 on 2026-11-27**):
- **C1**: the box on `Cmd+K` (macOS) as the mandate asks, but `Ctrl+Shift+K` instead of bare `Ctrl+K` on Windows/Linux (bare Ctrl+K deletes to end of line in bash/zsh and cuts in nano). The mandate itself says "preserve terminal Ctrl-key behavior", so this follows its own rule.
- **C2**: no toolbar row; the "context-sensitive toolbar" intent is met by contextual actions in strips and headers.
- **C12**: the three concepts are three configurations of one skeleton, not three skeletons (cheaper, and doesn't reopen safety decisions).
- **C7**: the mandate's palette is adopted with fixes (tertiary text, control border, no teal secondary accent, info = accent, pink broadcast). Fable corrected two of its own R1 tokens using computed numbers.
- **C8**: the mandate's budgets become never-exceed ceilings; ours stay the targets.

## SSH-ENGINE R1 resolution summary (Claude assessment)
Fable's review `docs/reviews/ssh/SSH_ENGINE_R1.md` (gate "SSH"): 4 blockers, 9 majors. Claude's response, with the test for each fix:
`docs/reviews/ssh/SSH_ENGINE_R1_response.md`. B1–B4, M1–M4, M6 and M9 are fixed; M7 and M8 are partly fixed. Deferred with reasons: M7 cache
(needs a benchmark first), F10, F11, F15, F17 pipe-owner check, F20. One deviation, recorded in ADR-0004 point 5: forwards stay on the
interim byte-capped pump instead of russh's stream, and the tunnel manager is gated on consumer-driven windows.

## VAULT-102 R1 resolution summary (Claude assessment)
Fable's review `docs/reviews/vault/VAULT_102_R1.md` (gates: vault, threat model). Claude's response, with the test for each fix:
`docs/reviews/vault/VAULT_102_R1_response.md`.
- **Fixed:** F1, F2 (identity stored in the OS keychain, item `trust.<provider>`), F5, F6, F8, F9, F13, F14, F15, F19, F21, F22, F23, F24.
- **Partly fixed:** F4 (empty scope refused and `prepare_release` card API; the in-pane card and the presence gate wait for the broker), F10, F16, F17.
- **Deviations (recorded in the ADR-0003 addendum):**
  - F10: `BW_SESSION` stays in MyXterm's own environment block because `remove_var` is `unsafe` and every crate forbids it; children get it blanked.
  - F12: external sources are disabled on Windows, since a Job Object needs `unsafe`.
  - F21: no `waitid(WNOWAIT)` on macOS, so the runner never kills after a reap.
- **Deferred with reasons:** F3 (`SecretInput` widget, required before the in-pane prompt), F7, F11, F18, F20, F25, F27, F28.

## PTY tap + Files R1 resolution summary (Claude assessment)
Fable's review `docs/reviews/terminal/PTY_TAP_AND_FILES_R1.md` (gates "terminal engine", "SFTP/transfer"): 3 blockers, 7 majors.
Claude's response with the test for each fix: `docs/reviews/terminal/PTY_TAP_AND_FILES_R1_response.md`. B1, B2, B3 (logic), M1, M2,
M3, M5, M6 part 2 and M7 are fixed; M4 partly. Decisions: the PTY tap moves to `crates/pty-tap` so `myxterm-terminal` is
`forbid(unsafe)` again; remote commands are constants with data out of band (ADR-0006); inline rename is not confirmed on PROD
(never replaces, reversible). Deferred with reasons in the response: M6 part 1 measurements, restore action for `*.myxterm-old`,
owner/sticky checks before descending, follow suspension during drags, the "needs answer" tab mark.

## DES-006 command bar R1 resolution summary (Claude assessment)
Fable's review `docs/design/fable/MENUBAR_R1.md` (gate: UI design); Claude's response `docs/design/fable/MENUBAR_R1_response.md`.
Adopted: one 34 px command bar, pinned by default, two states (no hover reveal), menus Session · Edit · View · Pane · Tools · Help
generated from one command table (macOS native menu bar too), ten buttons in four groups, measured-width overflow, BROADCAST colour
for multi-input, OS title bar kept on Windows/X11 and drawn controls only for client-side decorations (B1). Found and fixed: the
window close button bypassed the live-session guard. Decided: no confirm for Split on PROD (tooltip names the target). Deferred:
custom Windows title row (M04), Alt-tap setting, F10, enabled/checked fields in the table, Alt-chord conflicts in terminals.

## DES-007 premium redesign (Claude assessment)
Fable's spec `docs/design/fable/PREMIUM_R1.md` (gate: UI design), written after the owner called the UI "not premium".
Owner decisions taken under the autonomy grant, all as Fable recommended: D1 bundle JetBrains Mono (OFL-1.1, licence note
needed), D2 Hosts cards select on click and connect on double-click/Enter, D3 Files stays SSH-only for now, D4 indigo accent.
Commit 1 (tokens/primitives) done: graphite dark / warm-paper light / HC values, new roles BORDER, ACCENT_FILL, ON_ACCENT, STG,
tint/scrim/elevation/focus-ring helpers, radius scale, 36 px bars, four button kinds, tinted plates, borderless keycaps,
icon stroke 2; contrast test extended with Fable's new checks (passes). Commits 2-4 follow §8 of the spec.
- DES-007 D1 carried out 2026-11-28 with the owner's explicit OK to download: JetBrains Mono 2.304 (official release zip, SHA-256 recorded in THIRD_PARTY_LICENSES.md), Regular/Medium/Bold embedded, ligatures off app-wide (window root) and in the terminal font (cached, no per-frame allocation).

## FTP/Commander R1, slice 1 (Claude assessment)
Fable's review `docs/reviews/files/FTP_COMMANDER_R1.md` (gates SFTP/transfer, UI design); Claude's response
`docs/reviews/files/FTP_COMMANDER_R1_response.md`. Built Fable's step 1 in its order: engine folder copy and move (M1, M9),
per-connection transfer model shared by the dock and the Commander (M2), shared `FileList` + local source (M3, M10), then
the Commander tab from an SSH tab (M4). Decided: F6 = Move inside a Commander list (UI_SPEC §6 amended as Fable proposed);
non-F aliases ⌘⇧C/X/N (Alt+Shift off macOS); trash via the OS's own `/usr/bin/trash` (macOS 15+) or `gio trash`, no new
crate, permanent-with-count elsewhere; "Open in Commander" in Tools (Session menu is at its 12-row cap). Open for round 2:
conflict-card focus rule in the Commander, Alt+Shift aliases. FTP, the `RemoteFs` trait and a standalone SFTP kind not started.

## ENV_COLOUR_R1: environment colour, Light theme, folder glyph (Claude assessment)
Fable's review `docs/design/fable/ENV_COLOUR_R1.md` (gate: UI design), after the owner called the colours "too poison",
Light "too hard for the eyes", and asked for folder icons ("like the blue folders in macOS"). Before-shots in
`docs/design/fable/env-colour-r1-before/`. Adopted in full: colour in lists belongs to PROD (tinted plate), STG/LAB get a
quiet 6 px square + secondary label, right-aligned; PROD-only card edge; no folder roll-up (Claude's proposal 2 rejected:
"no marker" must keep meaning "unclassified"; a collapsed folder shows "N prod" instead); output colouring profiles
Off/Standard (default)/Rich with a contrast guard and a derived Muted; the §6.3 Light token set and §6.5 Light terminal
scheme; a filled slate folder glyph with its own `FOLDER` role. On the owner's "blue folders": Fable's slate with a blue
cast is the answer, not Finder blue, because blue already means selection/focus/primary action and saturated folders
would outnumber PROD marks at scale; Claude agrees. If the owner still wants a stronger blue after seeing it, that is a
one-token change to `FOLDER`. Split for implementation: lists/cards/Light/folder/sidebar (§2, §3, §5, §6.1-6.4, §7) in a
worktree agent; output colouring and the Light terminal scheme (§4, §6.5) by Claude.
