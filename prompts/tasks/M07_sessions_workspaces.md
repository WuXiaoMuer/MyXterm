# M07 — Sessions, import, workspaces

## T7.1 Session store & sidebar
**Do** SQLite (WAL + pragmas from PERFORMANCE_BUDGET, `prepare_cached`, single writer thread) as storage; the interactive
session filter is an **in-memory fuzzy index** (not FTS5 — check matcher license); FTS5 only for notes/history. Folders with inherited defaults, favorites, recent, tags, env classification (prod/staging/lab/custom), colors, icons, notes, templates, bulk edit/move/delete (confirm), duplicate, quick connect (`user@host:port`, `ssh://` URI handler), stats.
Sidebar: virtualized tree, incremental filter as you type, keyboard navigation, drag-drop.
**Perf** Search over 10k (and 100k stress) sessions within budget; sidebar scroll at display refresh rate.
**Gate** Generated 10k/100k fixtures; benchmark in CI; REG-013 (corrupt DB recovery) passes.

## T7.2 Importers
**Do** OpenSSH config, PuTTY (registry export/.reg), MobaXterm (.mxtsessions / documented INI), SecureCRT XML, Royal TS (where documented), CSV, JSON, native backup.
Preview → dry run → duplicate detection → conflict resolution → folder preservation → unsupported-field report → summary. Never decrypt proprietary credential stores; never silently drop fields.
**Gate** Importer fuzzing + malicious-file corpus (REG-025); round-trip native export/import is lossless.

## T7.3 Workspaces
**Do** Save/restore windows, tabs, splits, session refs, tunnel groups, file-browser state, sidebar state, notes, color, templates; quick switch from palette; duplicate/import/export/backup.
UI restoration is explicitly separate from reconnecting (configurable per workspace; never auto-run startup commands on restore without consent).
**Gate** Restore a 30-tab workspace within the budget; honest "reconnect?" UX verified.
