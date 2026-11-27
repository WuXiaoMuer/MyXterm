# Paste this to start every work session

```
Project: MyXterm. Follow CLAUDE.md strictly.
1. Read CLAUDE.md, docs/PROJECT_STATUS.md, docs/NEXT_ACTIONS.md (if they don't exist yet, start with prompts/tasks/M00_bootstrap.md card T0.1).
2. Open the task card named in NEXT_ACTIONS.md under prompts/tasks/ and execute exactly that card.
3. Check git status, recent commits and CI; re-run baseline tests for the area you touch.
4. Meet the card's Gate (tests, perf benchmarks, Fable review if marked). Do not mark anything done that isn't verified.
5. Commit on a branch, push, check CI. Update PROJECT_STATUS.md, NEXT_ACTIONS.md, features.toml, bugs.toml, CHANGELOG.md.
6. Report using the short status block below, then stop.

STATUS: card <id> — done | partial | blocked
Verified on: macOS <y/n> · Windows (CI) <y/n> · Linux (CI) <y/n>
Tests: passed/failed/skipped · Benchmarks vs budget: <numbers or n/a>
Fable: requested/received/decision
Commit/branch/PR/CI: <real values only>
Next: <card id + first step>
```

Shortcut once the pack is in place: **"run the next task"**.
