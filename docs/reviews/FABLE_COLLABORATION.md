# Fable collaboration log

Fable = `claude-fable-5-2`, run as a Claude Code subagent (Agent tool, `model: "fable"`), independent reviewer.
Fable files are authored by Fable and never edited by Claude. Claude's assessments live here and in the spec/budget files.

| Review ID | Date | Milestone | Topic | Rounds | Fable files | Decision record | Status |
|---|---|---|---|---|---|---|---|
| PERF-001 | 2026-11-27 | M02 prep | Architecture ranking, performance budget, hot paths, perf CI | 1 | `performance/FABLE_PERF_REVIEW_R1.md` | `../performance/PERFORMANCE_BUDGET.md` § "Claude assessment" | Agreed; budget **awaiting owner approval**; stack decided only by M02 bake-off |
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
