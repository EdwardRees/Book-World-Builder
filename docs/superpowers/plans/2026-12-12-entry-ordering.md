# Entry Ordering Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Drag (or Alt+↑/↓) entries into your own order within each type group on the World page; groups never reordered stay alphabetical.

**Architecture:** A nullable `entries.sort_order` column (migration 0014). Two small atomic backend commands set and clear a type's order. One ordering rule (ordered first by `sort_order`, then name) is used by the backend list and the frontend `groupEntries`. The World page adds drag, keyboard moves, a live announcement and a "Sort A–Z" button.

**Tech Stack:** Rust (rusqlite, `wf_commands!` command table), SvelteKit/Svelte 5, vitest.

**Spec:** `docs/superpowers/specs/2026-12-12-entry-ordering-design.md`

## Global Constraints

- Migration `0014_entry_order.sql`: `ALTER TABLE entries ADD COLUMN sort_order INTEGER;` only; registered in `src-tauri/src/db/mod.rs` as `("0014_entry_order", include_str!("migrations/0014_entry_order.sql"))`.
- Ordering rule everywhere: entries with a `sort_order` first (ascending), then entries without one by name (case-insensitive), then id.
- A new entry created in a type group that already has any `sort_order` gets `max(sort_order)+1`; in a group with none it stays NULL.
- `reorder_entries_cmd(db, world_id, entry_type, ordered_ids)`: one transaction; `ordered_ids` must be exactly the set of that world's entries of that type, each once (else `DbError::Invalid`, nothing changed); writes `sort_order = 1..n`; returns the group's `Vec<EntrySummary>` in the new order. `clear_entry_order_cmd(db, world_id, entry_type)`: sets that type's `sort_order` to NULL, returns the same list. Both declared once inside `wf_commands!` in `src-tauri/src/commands/mod.rs` and added to the handler list in `src-tauri/src/lib.rs` beside `reorder_chapters_cmd`.
- TypeScript: `EntrySummary` gains OPTIONAL `sort_order?: number | null` (optional so existing fixtures still type-check). `data.reorderEntries(worldId: string, type: EntryType, orderedIds: string[]): Promise<EntrySummary[]>` and `data.clearEntryOrder(worldId: string, type: EntryType): Promise<EntrySummary[]>` in `adapter.ts` and `make.ts` (`invoke('reorder_entries_cmd', { worldId, entryType: type, orderedIds })`, `invoke('clear_entry_order_cmd', { worldId, entryType: type })`).
- Scope: World page list only. Wiki, pickers, graph and published wiki must not change behaviour (they sort themselves or tolerate the new backend order).
- Dragging and Alt+arrows are disabled while a type filter other than "all" or a non-empty search is active; a visible note says why.
- Accessible: Alt+ArrowUp / Alt+ArrowDown on a focused entry moves it and keeps focus on it; a polite `role="status"` region announces "Name moved to position 3 of 12"; the Sort A–Z button is a real button with an accessible name per group.
- The browser build needs its Rust core rebuilt (`src-tauri/web-tests/build.sh web`) before the new commands work there.

## Review Focus

- A group with some ordered and some unordered entries (after a delete or an old entry): ordering stays stable and moving an entry produces a full 1..n numbering.
- Reorder with a stale id list (an entry deleted or added in another window): rejected as invalid, nothing changed, the page shows the error and reloads the list.
- Moving the first entry up or the last entry down is a no-op, with no call to the backend.
- Two groups reordered independently; an entry of another type in the id list is rejected.
- Filter or search active: no drag handles, no Alt+arrow moves, note visible; clearing the filter re-enables them.
- Sort A–Z on a group returns it to name order and keeps other groups' orders.
- Names that differ only by case or accents, and equal names (id tie-break), stay stable.

---

### Task 1: Backend column, ordering rule and commands

**Files:**
- Create: `src-tauri/src/db/migrations/0014_entry_order.sql`
- Modify: `src-tauri/src/db/mod.rs` (register migration), `src-tauri/src/commands/entries.rs` (`EntrySummary`, `SUMMARY_COLS`, `row_summary`, `list_entries` ORDER BY, `create_entry`, new `reorder_entries`, `clear_entry_order`), `src-tauri/src/commands/mod.rs` and `src-tauri/src/lib.rs` (commands), `src/lib/types.ts`, `src/lib/data/adapter.ts`, `src/lib/data/make.ts`
- Test: `mod tests` in `src-tauri/src/commands/entries.rs`; a dispatch test beside the existing ones in `src-tauri/src/web_files.rs` (pattern: `dispatch(&c, "reorder_chapters_cmd"…)`-style calls with camelCase args `worldId`, `entryType`, `orderedIds`)

**Interfaces:**
- Produces (Rust): `EntrySummary.sort_order: Option<i64>`; `pub fn reorder_entries(conn: &Connection, world_id: &str, entry_type: &str, ordered_ids: &[String]) -> DbResult<Vec<EntrySummary>>`; `pub fn clear_entry_order(conn: &Connection, world_id: &str, entry_type: &str) -> DbResult<Vec<EntrySummary>>` (both return `list_entries(conn, world_id, Some(entry_type))`).
- Produces (TS): `EntrySummary.sort_order?: number | null`, `data.reorderEntries`, `data.clearEntryOrder` as in Global Constraints.

- [ ] **Step 1: Write the failing Rust tests** (`cargo test --manifest-path src-tauri/Cargo.toml entry_order`), using the file's existing test helpers to create a world and entries:
  - `list_entries_is_alphabetical_until_ordered`: three characters "Cara", "Abe", "Bea" list as Abe, Bea, Cara with `sort_order` None.
  - `reorder_entries_sets_positions_and_lists_ordered_first`: reorder characters to [Cara, Abe, Bea]; `list_entries` returns that order with `sort_order` 1,2,3; places are unaffected (still alphabetical, `None`).
  - `reorder_entries_rejects_a_wrong_list`: missing id, extra id, duplicate id, an id of another type, an id of another world: each `Err(DbError::Invalid(_))` and the order unchanged.
  - `unordered_entries_follow_ordered_ones_by_name`: after ordering [Cara], add "Aaron" via a raw insert with NULL `sort_order`: list is Cara, Aaron, Abe… (ordered first).
  - `new_entry_in_an_ordered_group_goes_last`: after ordering, `create_entry("Zed")` gets `sort_order = max+1` and lists last; in an untouched group it stays `None`.
  - `clear_entry_order_returns_to_alphabetical_for_that_type_only`.
  - Dispatch test in `web_files.rs`: `reorder_entries_cmd` and `clear_entry_order_cmd` through `dispatch` with camelCase arguments return the reordered JSON list.

- [ ] **Step 2: Run to confirm they fail**

Run: `cargo test --manifest-path src-tauri/Cargo.toml entry_order`
Expected: FAIL (column and functions missing).

- [ ] **Step 3: Implement.** Migration file and registration; add `sort_order` to `EntrySummary`, `SUMMARY_COLS` (append, index 7) and `row_summary`; `list_entries` ORDER BY `(sort_order IS NULL), sort_order, name COLLATE NOCASE, id`; in `create_entry` (inside its transaction, before the INSERT) compute `SELECT max(sort_order) FROM entries WHERE world_id=?1 AND type=?2` and insert `max+1` when it is not NULL (add the column to the INSERT); `reorder_entries` validates the id set against `SELECT id FROM entries WHERE world_id=?1 AND type=?2` (same set comparison as `reorder_chapters`) and updates in one `unchecked_transaction`, also calling `world_changed(&tx, world_id)` as other entry mutations do; `clear_entry_order` updates `sort_order=NULL` for that world and type. Declare both commands in `wf_commands!` next to `reorder_chapters_cmd`, register in `lib.rs`. Update `types.ts`, `adapter.ts`, `make.ts`. Fix any other place that builds `EntrySummary` or `SUMMARY_COLS` rows (grep `EntrySummary {` and `SUMMARY_COLS`).

- [ ] **Step 4: Run to confirm they pass**

Run: `cargo test --manifest-path src-tauri/Cargo.toml && pnpm check`
Expected: all PASS, 0 errors.

- [ ] **Step 5: Commit**

```bash
git add src-tauri src/lib/types.ts src/lib/data
git commit -m "feat(entries): sort_order column with reorder and clear commands"
```

### Task 2: Frontend ordering rule and move helpers

**Files:**
- Modify: `src/lib/world.ts` (`groupEntries`; new helpers)
- Test: `src/lib/world.test.ts` (extend; create if absent following the repo's test style)

**Interfaces:**
- Consumes: `EntrySummary.sort_order?: number | null` from Task 1.
- Produces:
  - `groupEntries` (same signature) now sorts each group by the ordering rule (ordered first by `sort_order`, then name via `localeCompare(…, undefined, { sensitivity: 'base' })`, then id).
  - `export function moveInList(ids: string[], id: string, delta: -1 | 1): string[] | null` (returns a new array with `id` moved one place, or `null` when it cannot move, is absent, or at the edge).
  - `export function dropInList(ids: string[], dragId: string, targetId: string): string[] | null` (moves `dragId` to the position of `targetId`, like Outline's drop; `null` for no change).
  - `export function canReorder(filter: EntryType | 'all', search: string): boolean` (true only when filter is `'all'` and `search.trim() === ''`).

- [ ] **Step 1: Write the failing tests** with exact values: ordered entries `[{id:'b',sort_order:1,name:'Zed'},{id:'a',sort_order:2,name:'Abe'},{id:'c',sort_order:null,name:'Mia'},{id:'d',name:'Al'}]` group as b, a, d (Al before Mia), c; `moveInList(['a','b','c'],'b',-1)` is `['b','a','c']`, `moveInList(['a','b','c'],'a',-1)` is `null`, `moveInList(['a','b','c'],'c',1)` is `null`, unknown id `null`; `dropInList(['a','b','c'],'c','a')` is `['c','a','b']`, same id `null`; `canReorder('all','')` true, `canReorder('character','')` false, `canReorder('all','  x ')` false.

- [ ] **Step 2: Run to confirm they fail**

Run: `pnpm vitest run src/lib/world.test.ts`
Expected: FAIL.

- [ ] **Step 3: Implement** in `world.ts`.

- [ ] **Step 4: Run to confirm they pass**

Run: `pnpm vitest run src/lib/world.test.ts && pnpm check`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/lib/world.ts src/lib/world.test.ts
git commit -m "feat(entries): ordering rule and move helpers for the World list"
```

### Task 3: World page drag, keyboard moves and Sort A–Z

**Files:**
- Modify: `src/routes/world/+page.svelte`
- Modify: `CHANGELOG.md` (under `## 3.0.2`), `README.md` only if it lists World page features
- Test: `src/routes/world/world.page.test.ts` (new; follow `src/routes/chapters/chapters.page.test.ts` for how a route page is rendered with a mocked `$lib/data`)

**Interfaces:**
- Consumes: Task 1 `data.reorderEntries`, `data.clearEntryOrder`; Task 2 `groupEntries`, `moveInList`, `dropInList`, `canReorder`.

- [ ] **Step 1: Write the failing page tests** (mock `$lib/data`; entries: three characters and one place):
  - Alt+ArrowUp on the second character calls `data.reorderEntries(worldId, 'character', [id2, id1, id3])`, the list re-renders in the returned order, focus stays on that entry (`document.activeElement`), and a `role="status"` region says "<name> moved to position 1 of 3".
  - Alt+ArrowUp on the first entry and Alt+ArrowDown on the last make no call.
  - Dropping entry 3 on entry 1 (`dragstart` on 3, `dragover`/`drop` on 1) calls `reorderEntries` with `[id3, id1, id2]`.
  - With the type filter set to Characters, or with text in the search box: entries are not `draggable`, Alt+arrows make no call, and the text "Clear the filter and search to reorder" is visible; clearing both restores dragging.
  - "Sort A–Z" button (accessible name "Sort Characters A to Z") calls `data.clearEntryOrder(worldId, 'character')` and the list re-renders alphabetical; it is shown only on groups where some entry has a `sort_order`.
  - A rejected `reorderEntries` shows the error in `role="alert"`, and the list is reloaded from `data.listEntries` (assert it was called again).

- [ ] **Step 2: Run to confirm they fail**

Run: `pnpm vitest run src/routes/world/world.page.test.ts`
Expected: FAIL.

- [ ] **Step 3: Implement** in `+page.svelte`: per-group drag state and `draggable={allowed}` on the `<li>`; `onkeydown` on each entry button for Alt+ArrowUp/Down using `moveInList` over the group's current ids, calling `data.reorderEntries`, replacing `entries` with the returned group (merge by type: keep other types' entries, replace this type's), then refocusing the entry button via a `data-entry` attribute after the DOM updates (same technique as Outline's `refocus`); a visually-hidden polite `role="status"` for announcements (clear and set with a short timeout so repeats announce); drag/drop with `dropInList`; "Sort A–Z" button in each group header when `g.entries.some(e => e.sort_order != null)`; the filter note rendered when `!canReorder(filter, search)` and there is more than one entry in any group; on any error show it in the existing `error` alert and `await refresh()`. Add a `aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown"` to the entry buttons and a short tip line like the Outline's.

- [ ] **Step 4: Run the full checks**

Run: `pnpm check && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml`
Expected: all pass.

- [ ] **Step 5: CHANGELOG** under `## 3.0.2`: a paragraph describing dragging entries (or Alt+↑/↓) into your own order per type on the World page, "Sort A–Z", new entries go to the end of an ordered group, dragging is off while filtering or searching, other lists stay alphabetical, and that the order is stored in the world (it travels with backups). End with "Checked by automated tests only, not yet in a real window." (the controller edits this after a hand check).

- [ ] **Step 6: Commit**

```bash
git add -A
git commit -m "feat(entries): drag or Alt+arrow entries into your own order on the World page"
```
