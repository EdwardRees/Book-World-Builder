# Entry ordering (3.0.2)

Part of the 3.0.2 roadmap (entry ordering, graph portraits and pin undo, spelling [done], Find and Replace [done], whole family tree). Each is its own design; this one is a small change.

## Intent and why
The World page lists entries grouped by type, always alphabetical (`groupEntries` in `src/lib/world.ts`, and `ORDER BY name` in `list_entries`). A writer wants their own order, for example the protagonist first, by dragging characters (and any other type) into place.

## Goals
- Drag an entry up or down within its type group on the World page; keyboard users focus an entry and press Alt+↑ / Alt+↓ (same pattern as the chapter Outline). A live announcement says the new position.
- Each type group has its own order. A group the writer never reorders stays alphabetical.
- Once a group is ordered, a newly created entry goes to the END of it.
- A "Sort A–Z" control on a group clears its custom order.
- Dragging and Alt+arrows are disabled while a type filter or a search is active (a partial list cannot be reordered meaningfully), with a short visible note saying so.

## Non-goals / anti-goals
- No ordering across types, no custom folders, no sort by date or appearance, no per-book order (the order belongs to the world's entries).
- Other lists (wiki, pickers, the graph, published wiki) stay alphabetical this release; they must not change behaviour.
- A reorder must never lose, duplicate or rename an entry, and must never be partially applied.

## Constraints
- Storage: a new nullable `entries.sort_order INTEGER` column, added by an additive migration `0014_entry_order.sql` (all existing rows NULL; no data touched). It lives in the entries table, so backups, restore and the browser database carry it automatically.
- `EntrySummary` gains `sort_order: number | null` (Rust `EntrySummary` and `src/lib/types.ts`).
- New atomic command `reorder_entries_cmd(db, world_id: String, entry_type: String, ordered_ids: Vec<String>)`, declared once in `wf_commands!` (commands/mod.rs) and registered in lib.rs like `reorder_chapters_cmd`; TS `data.reorderEntries(worldId, type, orderedIds)`. It runs in one transaction, requires `ordered_ids` to be exactly the set of that world's entries of that type (otherwise `DbError::Invalid`, nothing changed), and writes `sort_order = 1..n`. A second command `clear_entry_order_cmd(db, world_id, entry_type)` sets that type's `sort_order` to NULL.
- Ordering rule (used by both `groupEntries` and `list_entries`): entries with a `sort_order` first, by it; entries without one after, by name (case-insensitive) then id. A new entry created in a group that has any `sort_order` gets `max(sort_order)+1` (done in `create_entry`); in a group with none it stays NULL.
- Deleting an entry leaves gaps; harmless (order is relative). Merging/duplicate/import paths that create entries go through `create_entry`, or leave NULL (alphabetical tail), which is fine.
- Works on desktop and in the browser build (command table generates the web dispatch; rebuild the wasm core with `src-tauri/web-tests/build.sh web` before trying the browser build).
- Accessible: draggable rows are also keyboard operable; a polite live region announces moves; the disabled-while-filtering note is visible text, not only a tooltip.

## Approaches
1. **A position column on `entries` (chosen).** Mirrors chapters' `position`; one atomic command; travels with backups.
2. A separate `entry_order` table. Leaves `entries` untouched but needs joins and cleanup. Rejected.
3. An ordered id list in settings. No migration, but breaks when entries are deleted or restored. Rejected.

## Decided with the user
Drag-to-reorder characters (and every type) into their own order; approach 1.

## Assistant's calls (open to correction)
- Scope is the World page list only (see non-goals); the backend order change makes `list_entries` return manual order first, so any consumer that relies on backend order sees it, and consumers that sort by name themselves are unaffected.
- The reorder command takes the FULL id list of the group, like `reorder_chapters`, rather than a single move.
- Appending new entries at the end of an ordered group (rather than alphabetical place) matches "my order" semantics.
- "Sort A–Z" asks no confirmation (it is undone by dragging again; nothing is lost but the order).

## Left to the builder
Drag visuals (drop indicator), the exact wording of the note and live announcements, where the "Sort A–Z" button sits in the group header, test layout.
