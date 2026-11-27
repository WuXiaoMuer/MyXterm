Review ID:            ARCH-001
Date:                 2026-11-27
Milestone / card:     M01 / T1.5 requirements freeze
Topic:                Is the frozen requirement set (P0/P1/P2) right, achievable, and consistent with the research?
Round:                1

## Problem statement
M01 research is complete (MobaXterm inventory, 140-defect database, 30-competitor analysis, dependency/licence audit, design research).
Before the M02 bake-off we freeze scope, so that prototypes are measured against the right requirements.

## Requirements and constraints
`docs/REQUIREMENTS.md` (scope, tiers, NFRs, research changes), `docs/features.toml` (178 rows: 91 P0 / 56 P1 / 31 P2),
`docs/bugs.toml` (REG-001…057, MOBA-001…140), UI_SPEC v1.1, PERFORMANCE_BUDGET (approved), CLAUDE.md.

## Existing implementation
Only tooling: `cargo xtask status`, the `mxbench` harness. First baseline: Terminal.app 2.15 at 18–30 MB/s (32 MiB, 5 runs, median),
`benchmarks/results/2026-11-27-baseline-macos/`.

## Claude proposal
Freeze as in REQUIREMENTS.md §2–4: P0 = 91 rows incl. 16 new from MobaXterm parity (installers, config backups, xterm baseline, zoom, paste pacing,
close guards, link detection, bell, shell-profile detection, paste-risk analysis, startup command, algorithm preferences, open-state in the tree,
duplicate/clone, named credentials, transfer conflict policy) and from competitors (synchronized output, keyboard copy mode and hints, reproducible builds).
X11 forwarding → P1; RDP stays P2 (flagged as a migration blocker).

## Alternatives
| Option | Advantages | Disadvantages |
|---|---|---|
| A. Freeze as proposed (91 P0) | full MobaXterm parity for terminal/SSH/files on day one | large v1.0; quality bar at risk |
| B. Lean v1.0 (~60 P0), move polish rows (zoom, pacing, link detection, credential profiles, copy mode…) to v1.1 | ships sooner | migrants hit missing basics; weaker first impression |
| C. Raise RDP to P0 | covers mixed Windows/Linux admins | the biggest single integration; delays everything |

## Test strategy
P0 acceptance criteria per row (being drafted into `docs/research/data/p0_acceptance.toml`), REG suite, UI_SPEC §11/§12 gates, perf budget.

## Questions for Fable
See REQUIREMENTS.md §5 (P0 achievability, hidden migration blockers, PERF-001 corrections vs the bake-off, and the 11 design-research items).

## Fable response
Link: `docs/reviews/architecture/FABLE_ARCH-001_R1.md` (written by Fable; never edited by Claude)

## Claude assessment
Agree with every point. The strongest are §3 (kill gates instead of a two-stack comparison, now that Qt and Slint are out) and §5.1 (the shared transport was an
unmeasured bet). I ran a first version of gate 5 straight away (T2.4 spike, `docs/architecture/SSH_STACK_EVAL.md`): median echo is unaffected by a bulk
transfer on the same connection, but p99 roughly doubles at 50 ms RTT, so Fable's concern is confirmed and mitigations are now required (REG-058).
§5.6 (evidence base vs persona) is also right: telnet and gateway logins are promoted.

## Agreed decision
REQUIREMENTS.md §6–8 and the features.toml changes (90 P0 rows with waves and acceptance criteria). M02 rewritten as ordered gates. UI_SPEC v1.2 applies RF-1…11. O-1 reopened.

## Unresolved disagreements
None.

## Supporting evidence
`docs/research/*` (T1.1–T1.4), `docs/design/DESIGN_RESEARCH.md` §9 (T3.0 raise list), baseline JSON above.

## Required tests
(pending)

## Final implementation status
adopted 2026-11-27 (requirements frozen)
