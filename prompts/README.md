# MyXterm prompt pack (V3)

| File | What it is |
|---|---|
| `../CLAUDE.md` | Constitution. Auto-loaded by Claude Code every session. Short, stable rules. |
| `PROMPT_REVIEW.md` | What was wrong with the V2 master prompt and what changed. |
| `RUN_NEXT.md` | The one prompt you paste to start any work session. |
| `tasks/M00…M14_*.md` | ~45 task cards, one card ≈ one session. Each has Goal / Read / Do / Gate / Perf / Fable. |
| `../docs/performance/PERFORMANCE_BUDGET.md` | Hard numeric speed targets + how they are measured. |
| `../docs/design/UI_SPEC.md` | UI/UX spec of every interface element, agreed with Fable. |
| `../docs/design/fable/` , `../docs/reviews/` | Fable's own review files (verbatim, never edited by Claude). |

## Order and tiers
```
M00 Bootstrap ─► M01 Research (parallel) ─┐
                 M02 Bake-off + perf harness ┴► M03 Design system ─► M04 Foundation
  ─► M05 Terminal ─► M06 SSH ─► M07 Sessions/Workspaces ─► M08 Files ─► M09 Tunnels/Serial → RC  = v1.0 (P0)
  ─► P1 cards inside M08/M09 (built-in editor, snippets, Run-on-N, broadcast)
  ─► M10 Protocols (telnet/mosh = P1; RDP/VNC/X11/FTP/S3 = P2) ─► M11 Toolbox/Ops (mixed P1/P2)   = v1.x
  ─► M12 Enterprise/Plugins/AI ─► M13 Hardening & Release ─► M14 Maintenance                      = P2 + release
```
M13's release tasks run once at the end of P0 (v1.0) and again for each later tier.

## Tips
- One card per session keeps context clean. If a card is too big for one session, the agent splits it and records sub-steps in `docs/NEXT_ACTIONS.md`.
- Cards marked **Fable gate** must not be closed until the Fable review file exists and decisions are recorded.
- Cards marked **Owner gate** need your yes/no (name, visibility, money, installs, production access).
