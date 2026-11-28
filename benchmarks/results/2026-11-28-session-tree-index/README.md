# Sessions-tree index, 10,000 sessions (SESSION_TREE_R1 slice 0.2)

**Probe:** `cargo run --profile fast -p tree-index` (`benchmarks/tree-index`). It compiles the sidebar's own
`apps/desktop/src/session_tree.rs`, builds a synthetic inventory (10,000 sessions; 20 sites × 4 roles × racks,
867 folders of which 770 are leaf folders; documentation addresses only) and times each step 41 times.

**Host:** M1 Pro, macOS 26.6, `fast` profile, load average ~13 (other builds running). Three runs; the figures are
the medians of each run's median / p99.

| Step | When it runs | p50 | p99 | Budget |
|---|---|---|---|---|
| `Store::folders()` (now a set, was `Vec::contains`) | once per store change | 3.1 ms | 3.4 ms | – |
| `Index::build` (nodes, natural sort, recursive counts, lower-cased search text) | once per store change | 5.2 ms | 5.9 ms | tree load ≤ 30 ms (with the line above: ~8.3 ms) |
| Visible rows, nothing collapsed (10,891 rows) | once per collapse / expand | 0.03 ms | 0.05 ms | – |
| Filter keystroke ("sw-1", "fw site-07") | once per keystroke | 0.085 ms | 0.095 ms | p50 ≤ 3 ms, p99 ≤ 10 ms |

**Per frame:** nothing from this table. The sidebar is a `uniform_list` and builds elements only for the visible rows
(about 30 at 900 px); rows refer to entries by index, so no `Entry` is cloned per row per frame.

**Not measured:** the frame itself (element build + layout + paint of the visible rows) and scroll / arrow-key repeat
in the running app; the 10k demo store is not wired to the app yet. Those numbers are **proposed** until an in-app
trace exists. The index is built on the UI thread (8 ms at 10k, about one 120 Hz frame per store change); the budget
line says "off main thread", which this does not do yet.
