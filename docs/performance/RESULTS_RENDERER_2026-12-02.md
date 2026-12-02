# Renderer frame cost: before and after damage tracking (2026-12-02)

Work: FULL_REVIEW_2026-12-02 Group A (F-PERF-1, F-PERF-3, F-COR-2), branch `perf/renderer-damage`, feature TERM-002.
Raw results: `benchmarks/results/2026-12-02-renderer-damage/*.json` (`mxbench show <file>`).

## What is measured

`mxbench frame` (new, `benchmarks/mxbench/src/frame.rs`) drives a real stream `Session` fed from memory (the same
reader → filter → parser path as the built-in SSH engine, telnet and serial) at 120 × 40 and times **the terminal
side of one frame**: what the renderer takes from the session before it paints.

- `before` / `rebuild`: `Session::snapshot`, a new `Snapshot` per frame (what the view did up to this change).
- `after` / `damage`: `Session::snapshot_into`, one kept `Snapshot` refreshed row by row.
- Scenarios: `idle` (nothing changed), `row` (one row rewritten: typing, a status line), `scroll` (one new line
  scrolls the screen), `full` (all 40 rows rewritten); each with plain ASCII, colour (an SGR change every 6 cells,
  a background every third run) and CJK (wide characters).
- Only the frame is timed and its allocations counted (counting global allocator, measuring thread only). Input is
  generated before timing and parsed on the session's own thread before the frame starts.
- Each figure: median over 7 runs of the per-run median of 300 frames (30 warm-up frames per run).

**Not measured here:** GPUI's text shaping, painting and scene building (they need a window). The view's per-row
cache removes our share of that work for unchanged rows (no `String`, `SharedString`, `TextRun` list, `shape_line`
call or highlighter pass per unchanged row), but its effect on the real frame time is **not measured**.
`MYXTERM_FRAME_TRACE=1` makes the app print p50 / p99 / max of `snapshot_into`, `paint_grid` and rows built every
240 painted frames, for that measurement (owner, on screen; see "Still open").

## Machine and noise

MacBook Pro M1 Pro (8 CPU), 16 GB, macOS 26.6, `fast` profile (opt-level 3, no LTO). The Mac is shared with other
agents' builds. Load averages at the start of each run (1 / 5 / 15 min): before 1.60 / 1.93 / 2.51, after (damage)
1.43 / 1.95 / 2.55, after (rebuild path) 1.39 / 1.94 / 2.54. Run-to-run spread inside one result is mostly under
2 %, with single outliers up to ~30 % (e.g. `full-plain` before: median 66 µs, max 85 µs). A first set of after-runs
taken at load ~5.3 gave the same allocation counts and times within ~5 % (superseded by the files above).
"Before" is the base commit `036d83f` (origin/main `bebc9ec` + the bench commit), built and run the same hour.

## Results (median per frame: time / heap allocations)

| Scenario | Text | Before: `snapshot` | After: `snapshot` (still there, for tests) | **After: `snapshot_into`** | Speed-up |
|---|---|---|---|---|---|
| idle | plain | 63.8 µs / 241 | 47.8 µs / 241 | **1.1 µs / 0** | 59× |
| idle | colour | 96.0 µs / 361 | 70.4 µs / 361 | **1.5 µs / 0** | 64× |
| idle | cjk | 47.4 µs / 281 | 33.9 µs / 281 | **0.7 µs / 0** | 71× |
| row | plain | 67.8 µs / 241 | 51.4 µs / 241 | **1.2 µs / 0** | 58× |
| row | colour | 99.8 µs / 361 | 74.2 µs / 361 | **1.6 µs / 0** | 63× |
| row | cjk | 50.3 µs / 281 | 36.9 µs / 281 | **0.8 µs / 0** | 67× |
| scroll | plain | 67.8 µs / 241 | 51.5 µs / 241 | **41.0 µs / 0** | 1.7× |
| scroll | colour | 99.8 µs / 361 | 74.5 µs / 361 | **57.5 µs / 0** | 1.7× |
| scroll | cjk | 52.3 µs / 281 | 36.8 µs / 281 | **24.5 µs / 0** | 2.1× |
| full | plain | 66.2 µs / 241 | 50.5 µs / 241 | **41.0 µs / 0** | 1.6× |
| full | colour | 98.2 µs / 361 | 72.4 µs / 361 | **55.5 µs / 0** | 1.8× |
| full | cjk | 49.4 µs / 281 | 35.8 µs / 281 | **24.0 µs / 0** | 2.1× |

Reading:
- Idle and one-row frames: from O(screen) to O(changed rows); the remaining ~1 µs is the lock, alacritty's damage
  scan, the selection/hover/find compares and one row check (alacritty damages the cursor row every frame; that row
  is refilled into a spare buffer and keeps its version when it is unchanged).
- Scroll and full: every row really changes (alacritty reports full damage on any scroll), so each row is rebuilt,
  but into reused buffers: 0 allocations and ~40 % less time. The direct row walk is also why the old `snapshot`
  path got ~25 % faster ("After: `snapshot`" column).
- The terminal lock is held for the frame's duration: idle/typing frames now hold it ~1 µs instead of ~50–100 µs,
  so the parser waits correspondingly less while a pane is visible (not measured separately).

## Allocation tests (CI)

`crates/terminal/tests/frame_alloc.rs` (counting allocator): after warm-up, `snapshot_into` allocates nothing for an
unchanged frame (and reports 0 rows changed), one changed row (exactly 1 row changed), a scrolled screen and a fully
rewritten screen, in plain, colour and CJK text; selection changes refill only the rows involved, without
allocating; the view's `RowCache` hit path allocates nothing and rebuilds only the changed row. Not covered: frames
while a find is active (its regex pass over the view runs per frame) and GPUI.

`crates/terminal/tests/frame_diff.rs` checks correctness of the kept frames against freshly built ones under random
output and UI operations (30 seeds × 400 steps in CI; 300 seeds passed locally). Removing the mark, selection or
hover invalidation each makes it fail.

## Notices (F-PERF-3, F-COR-2)

`frame_alloc.rs::a_flood_of_titles_bells_and_output_sends_a_bounded_number_of_notices`: 100,000 OSC 0 titles, bells
and output in one burst send exactly one Title, one Bell and one Damage notice until the UI takes them; the kept title
is the latest, cut to 256 characters. UI wake-ups per tab are therefore bounded by frames taken (a tab that isn't drawn
wakes the UI once). Wake-up rate under a real flood: **not measured**.

## Still open

1. In-app frame time (GPUI side) with `MYXTERM_FRAME_TRACE=1`: idle, typing, `cat` of a large file, scrolling back,
   a full-screen app; before/after needs a build of the base commit too. Budget rows "Frame build+submit under
   streaming" and "Idle, 1 tab" stay **not measured**.
2. Scrolling output rebuilds (and re-shapes through GPUI's own layout cache) every row; a content-keyed row cache was
   deliberately left out until (1) shows it is needed (RENDERER_DAMAGE_R1 M6b).
3. Windows and Linux: not measured, not verified.
