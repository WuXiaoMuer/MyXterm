# M07 — Sessions, import, workspaces

## T7.1 Session store & sidebar
**Do** SQLite (WAL + pragmas from PERFORMANCE_BUDGET, `prepare_cached`, single writer thread) as storage; the interactive
session filter is an **in-memory fuzzy index** (not FTS5 — check matcher license); FTS5 only for notes/history. Folders with inherited defaults, favorites, recent, tags, env classification (prod/staging/lab/custom), colors, icons, notes, templates, bulk edit/move/delete (confirm), duplicate, quick connect (`user@host:port`, `ssh://` URI handler) and **paste-to-connect**: parse `ssh [-p N] [-l user] [-J jump] [-i key] user@host` and `ssh://` safely (allow-listed options only, no shell evaluation), show the interpreted settings, never execute anything (spec DES-003 C10), stats.
Sidebar: virtualized tree, incremental filter as you type, keyboard navigation, drag-drop.
**Perf** Search over 10k (and 100k stress) sessions within budget; sidebar scroll at display refresh rate.
Linked folders (UI_SPEC §7): TOML file per session, UUIDs, round-trip fidelity (comments/order/unknown keys), files are truth for linked subtrees,
no secrets in files, per-user local-override layer, OS file events, read-only linked `~/.ssh/config`, "Export all to TOML tree", "Convert folder to linked".
Settings scope chain with a top **Policy** scope and a "locked by policy" state on every setting row (policy *file* is P1).
**Gate** Generated 10k/100k fixtures; benchmark in CI; REG-013 (corrupt DB recovery) passes; TOML round-trip + inline-secret rejection tests.

## T7.2 Importers
**Do** OpenSSH config, PuTTY (registry export/.reg), MobaXterm (.mxtsessions / documented INI), SecureCRT XML, Royal TS (where documented), CSV, JSON, native backup.
Preview → dry run → duplicate detection → conflict resolution → folder preservation → unsupported-field report → summary. Never decrypt proprietary credential stores; never silently drop fields.
MobaXterm import is the **first-run hero flow** (Fable R2 §2i): auto-detect, offer on first launch, ≤ 2 steps, ≤ 60 s to a connected imported session, 1-step undo.
**Gate** Importer fuzzing + malicious-file corpus (REG-025); round-trip native export/import is lossless; hero-flow step/time targets met.

## T7.3 Workspaces (basic = P0, cold tabs)
**Do** Workspace **modes as layout presets** on the same skeleton (Focus, Workstation, Operations, File Management, Investigation; per DES-003 C3), user-saved templates; switching never drops connections or terminal state.
Save/restore windows, tabs, splits, session refs, tunnel groups, file-browser state, sidebar state, notes, color, templates; quick switch from palette; duplicate/import/export/backup.
UI restoration is explicitly separate from reconnecting (configurable per workspace; never auto-run startup commands on restore without consent).
**Gate** Restore a 30-tab workspace within the budget; honest "reconnect?" UX verified.
