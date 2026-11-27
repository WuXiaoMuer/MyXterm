# Review record template

Copy to `docs/reviews/<area>/<ID>_<topic>.md` (Claude's side) when you request a review. Fable writes its own response file;
Claude **links** it here and never edits or paraphrases it as if Fable said it. Areas: `architecture`, `design`, `security`, `performance`, `releases`.
ID prefixes: `ARCH-`, `DES-`, `SEC-`, `PERF-`, `REL-` + three digits, incrementing per prefix (see the table in `FABLE_COLLABORATION.md`).

```markdown
Review ID:            <PREFIX-NNN>
Date:                 <YYYY-MM-DD>
Milestone / card:     <e.g. M02 / T2.5>
Topic:                <one line>
Round:                <1, 2 (max 2 rounds; then decide with evidence)>

## Problem statement
<what has to be decided and why now>

## Requirements and constraints
<links to UI_SPEC / PERFORMANCE_BUDGET / CLAUDE.md sections; platform constraints; licence constraints>

## Existing implementation
<files, commits, measured numbers; "none" if greenfield>

## Claude proposal
<the proposal, with security, performance and cross-platform implications>

## Alternatives (at least one)
| Option | Advantages | Disadvantages |
|---|---|---|

## Test strategy
<how we would know the decision was right: benchmarks, prototypes, tests>

## Questions for Fable
1. <specific, answerable questions; ask for criticism, not approval>

## Fable response
Link only: `<path to the Fable-authored file>` (written by Fable; never edited by Claude)

## Claude assessment
<agree / disagree per point, with evidence; clearly Claude's analysis, not Fable's>

## Agreed decision
<the decision, and who decided (Claude, by evidence; owner, if it's an owner gate)>

## Unresolved disagreements
<none, or each point + why it was decided anyway>

## Supporting evidence
<benchmark files, prototype commits, test runs: real artifacts only>

## Required tests
<tests/benchmarks the decision obliges us to keep>

## Final implementation status
<planned | in progress | implemented in <commit> | superseded by <ID>>
```
