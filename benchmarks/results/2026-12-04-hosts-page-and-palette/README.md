# Hosts page and palette at 10,000 sessions, before and after the cached host index (P1-9, P1-10)

**Probe:** `cargo run --profile fast -p host-index` (`benchmarks/host-index`). It compiles the app's own
`apps/desktop/src/host_index.rs` (the new code) and `apps/desktop/src/host_index_reference.rs` (the old code, kept
unchanged as the reference the app's tests compare against; before = `origin/main` at 6835dc3). The inventory is the
one `benchmarks/tree-index` uses (10,000 sessions; 20 sites × 4 roles × racks; documentation addresses only), in a
store order that is not the page's order, plus 40 `~/.ssh/config` imports. Every step is timed 41 times.

**Host:** M1 Pro, macOS 26.6, `fast` profile, load average ~14 (other builds running). Three runs; the figures are the
medians of each run's median / p99.

## Hosts page (P1-9)

Before, every frame of the Hosts tab cloned and sorted every matching session (two `to_lowercase()` per comparison),
then built the sorted flat list twice more (row count, visible rows). After, the order is kept as indices: sorted once
per store change, filtered once per filter change, and a frame reads it and clones only the rows on screen (30 here).

| Step | When it runs | p50 | p99 |
|---|---|---|---|
| Before: list work of one frame, no filter (10,040 rows) | every frame | 56.4 ms | 68.8 ms |
| Before: same, filter "sw-1" (798 rows) | every frame | 16.4 ms | 28.8 ms |
| Before: same, filter "fw site-07" (130 rows) | every frame | 14.8 ms | 19.8 ms |
| After: list work of one frame (any of the three) | every frame | 0.010 ms | 0.02 ms |
| After: sort + search texts | once per store change | 7.2 ms | 15.9 ms |
| After: filter | once per filter keystroke | 0.165 ms | 0.20 ms |

Budget (`docs/performance/PERFORMANCE_BUDGET.md`): session filter per keystroke p50 ≤ 3 ms, p99 ≤ 10 ms. The filter
step is inside it (one of the three runs had a single 3.2 ms outlier under load). The once-per-store-change step runs
on the UI thread, like the sidebar's index (about 8 ms, `2026-11-28-session-tree-index`); together about 15 ms per store
change, inside "main-thread longest task never > 50 ms" but more than one 120 Hz frame.

## Palette, typed query (P1-10)

Before, every call scored all hosts (a lower-cased `String` and a `Vec<char>` per text, three texts per host), cloned
an id per match and sorted all matches; the input's change and the frame after it each made a call (two per
keystroke), and so did every arrow key and every other frame while the palette was open. After, the texts are
lower-cased once per store change, the hosts are scored once per query without allocating per host, only the best 50
are kept (the list never shows more), and every later call for the same query reads the stored hits.

| Step | When it runs | "s" (10,040 match) | "sw-1" (950) | "fw site-07" (260) | "prod rack 3" (647) |
|---|---|---|---|---|---|
| Before: one call, p50 / p99 | twice per keystroke; every arrow key and frame | 11.5 / 17.0 ms | 9.7 / 14.2 ms | 10.0 / 20.3 ms | 10.6 / 16.4 ms |
| After: first call for a query, p50 / p99 | once per keystroke | 0.26 / 0.58 ms | 0.51 / 1.58 ms | 0.56 / 1.58 ms | 0.66 / 2.17 ms |
| After: later calls, p50 / p99 | every arrow key and frame | 0.001 / 0.009 ms | 0.001 / 0.004 ms | 0.001 / 0.004 ms | 0.001 / 0.002 ms |

Lower-casing the texts: 4.1 ms p50, 9.1 ms p99, once per store change, on the first typed query after it.

**Same results:** `apps/desktop/src/host_index.rs` tests compare old and new on generated inventories (mixed case,
equal names, non-ASCII names, nested and missing folders): the page's rows for 16 filters, the fuzzy score for every
query and text pair, and the palette's best hosts and match count for 20 queries.

**Not measured:** the frame itself (element build, layout and paint) and the rest of a palette call (open tabs,
commands and saved workspaces are still scored per call; about 150 short texts) in the running app; these are numbers
of the list and scoring code only, not frame times. Windows and Linux: not measured. The card view above 200 hosts is
not in the table: it now builds at most 200 cards per frame instead of one per host, but still walks the rows once per
frame to group them.
