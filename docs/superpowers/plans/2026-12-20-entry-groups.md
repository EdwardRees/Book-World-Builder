# Entry Groups Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let the writer gather entries into named, manually ordered groups (e.g. a family of characters) in World → Entries.

**Architecture:** A new `entry_groups` table plus a nullable `entries.group_id`. One atomic command, `save_entry_layout`, stores the whole arrangement of a type (group order, members and their order, ungrouped list), so drag, keyboard and the "Move to group" menu all just compute a new layout client-side and save it. `list_entries` stays alphabetical; the page applies the saved order, as it does today with `sort_order`.

**Tech Stack:** Rust (rusqlite, Tauri commands via `wf_commands!`, also built to wasm), SvelteKit/Svelte 5, vitest.

**Spec:** `docs/superpowers/specs/2026-12-20-entry-groups-design.md`

## Global Constraints

- Groups are per entry type; an entry is in at most one group; no inference from Family entries or memberships.
- Do not reuse `parent_id`. Do not change ordering anywhere except the World → Entries page (wiki, pickers, audit unchanged).
- Deleting a group never deletes entries (members become ungrouped). Changing an entry's type clears its group.
- New entries are created ungrouped. Existing data migrates to "all ungrouped" (lists look unchanged).
- Every command is declared once in `wf_commands!` (`src-tauri/src/commands/mod.rs`) and listed in `generate_handler!` (`src-tauri/src/lib.rs`); a test fails if they disagree. `dir`/`path` rules in WEB.md do not apply (no file arguments).
- Accessibility: every drag action has a keyboard/menu equivalent; announcements via the existing `announce()`.

## Review Focus

- Deleting a group that has members: members survive, ungrouped, order kept.
- Saving a layout while another window/tab added an entry (list no longer matches): rejected with the "list changed, refreshed" path, nothing half-saved.
- Layout naming an entry of another type, or a group of another type/world: rejected.
- Empty group names, whitespace-only names, very long names (cap at 80 chars): rejected/trimmed.
- Search active: matching entries still show under their group header; empty groups hidden; reordering disabled as today.
- A migrated old database (user_version 15) gains the table/column and every entry is ungrouped.

---

## File Structure

- Create `src-tauri/src/db/migrations/0016_entry_groups.sql` — schema.
- Create `src-tauri/src/commands/entry_groups.rs` — group CRUD and `save_entry_layout` (+ its Rust tests).
- Modify `src-tauri/src/db/mod.rs` (register migration), `src-tauri/src/commands/entries.rs` (summary `group_id`, type-change clears group), `src-tauri/src/commands/mod.rs` and `src-tauri/src/lib.rs` (commands).
- Modify `src/lib/types.ts`, `src/lib/data/adapter.ts`, `src/lib/data/make.ts` (TS surface).
- Modify `src/lib/world.ts` (+ `src/lib/world.test.ts`) — pure layout helpers.
- Modify `src/routes/world/+page.svelte` (+ `world.page.test.ts`) — UI.
- Modify docs: `IDEA.md` (schema), `README.md`, `CHANGELOG.md`.

---

### Task 1: Schema, group records and entry `group_id`

**Files:**
- Create: `src-tauri/src/db/migrations/0016_entry_groups.sql`, `src-tauri/src/commands/entry_groups.rs`
- Modify: `src-tauri/src/db/mod.rs:19` (MIGRATIONS), `src-tauri/src/commands/entries.rs` (`EntrySummary`, `SUMMARY_COLS`, `row_summary`, `update_entry`), `src-tauri/src/commands/mod.rs`, `src-tauri/src/lib.rs`

**Interfaces:**
- Produces (Rust, in `entry_groups.rs`, `pub`):
  - `struct EntryGroup { id: String, world_id: String, entry_type: String /* serde "type" */, name: String, sort_order: i64, collapsed: bool }` (Serialize, Clone, Debug, PartialEq)
  - `fn list_entry_groups(conn: &Connection, world_id: &str) -> DbResult<Vec<EntryGroup>>` (ordered by type, sort_order, id)
  - `fn create_entry_group(conn: &Connection, world_id: &str, entry_type: &str, name: &str) -> DbResult<EntryGroup>` (name trimmed, 1..=80 chars else `DbError::Invalid`; `check_type`; sort_order = max+1 within world+type, first is 1)
  - `fn rename_entry_group(conn: &Connection, id: &str, name: &str) -> DbResult<EntryGroup>` (same name rules; `DbError::NotFound` if missing)
  - `fn delete_entry_group(conn: &Connection, id: &str) -> DbResult<()>`
  - `fn set_entry_group_collapsed(conn: &Connection, id: &str, collapsed: bool) -> DbResult<EntryGroup>`
  - `EntrySummary` gains `pub group_id: Option<String>`.
- Commands (in `wf_commands!`): `list_entry_groups_cmd(db, world_id)`, `create_entry_group_cmd(db, world_id, entry_type, name)`, `rename_entry_group_cmd(db, id, name)`, `delete_entry_group_cmd(db, id)`, `set_entry_group_collapsed_cmd(db, id, collapsed)`.

- [ ] **Step 1: Write failing tests** in `entry_groups.rs` `#[cfg(test)]` (reuse the `setup()` pattern from `entries.rs:914`): `create_numbers_groups_per_type` (two characters groups get 1,2; a place group gets 1), `create_rejects_blank_and_overlong_names`, `rename_and_collapse_round_trip`, `delete_group_ungroups_members_and_keeps_entries` (set `group_id` by SQL, delete group, entry still exists with `group_id` None and its `sort_order` untouched), `type_change_clears_group` (via `update_entry` changing type), `summary_carries_group_id`, and in `db/mod.rs` tests `migration_0016_leaves_existing_entries_ungrouped` (build a v15 DB with `migrate_to(&conn, 15)`, insert an entry, `migrate`, assert `group_id` NULL and table empty).
- [ ] **Step 2: Run** `cd src-tauri && cargo test --lib entry_group` → FAIL (items undefined).
- [ ] **Step 3: Implement.** SQL: `CREATE TABLE entry_groups (id TEXT PRIMARY KEY, world_id TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE, entry_type TEXT NOT NULL, name TEXT NOT NULL, sort_order INTEGER NOT NULL, collapsed INTEGER NOT NULL DEFAULT 0)`; `ALTER TABLE entries ADD COLUMN group_id TEXT REFERENCES entry_groups(id) ON DELETE SET NULL;` index on `entries(group_id)`. Register as `("0016_entry_groups", include_str!(...))`. Add `group_id` as column 9 of `SUMMARY_COLS`/`row_summary`. In `update_entry`, when `entry_type != cur.summary.entry_type` also set `group_id=NULL` (extend the existing UPDATE). Wire the module and five commands exactly like `family` commands are wired (mod declaration, `wf_commands!` entries, `generate_handler!`).
- [ ] **Step 4: Run** `cargo test --lib` → all pass (this includes the command-list agreement test).
- [ ] **Step 5: Commit** `feat(entries): entry_groups table, group CRUD, group_id on summaries`.

### Task 2: Atomic layout save

**Files:** Modify `src-tauri/src/commands/entry_groups.rs`, `commands/mod.rs`, `lib.rs`.

**Interfaces:**
- Consumes: Task 1 items; `entries::list_entries`, `entries::check_type` (make `pub(super)` if private).
- Produces: `struct EntryLayoutSlot { group_id: Option<String>, entry_ids: Vec<String> }` (Deserialize), `struct EntryLayout { entries: Vec<EntrySummary>, groups: Vec<EntryGroup> }` (Serialize), `fn save_entry_layout(conn: &Connection, world_id: &str, entry_type: &str, slots: &[EntryLayoutSlot]) -> DbResult<EntryLayout>`; command `save_entry_layout_cmd(db, world_id, entry_type, slots: Vec<EntryLayoutSlot>) -> DbResult<EntryLayout>`.

- [ ] **Step 1: Write failing tests:** `layout_sets_groups_positions_and_group_order` (groups G1,G2; slots `[G2:[a,b], G1:[c], None:[d]]` → group sort_orders G2=1,G1=2; entries sort_order a1 b2 c3 d4; `group_id`s set; returned `EntryLayout` matches), `layout_rejects_missing_entry`, `layout_rejects_duplicate_entry`, `layout_rejects_entry_of_other_type`, `layout_rejects_foreign_or_missing_group`, `layout_requires_every_group_of_the_type_once` (empty slots allowed), `layout_failure_changes_nothing` (invalid layout leaves rows as before), `layout_with_no_groups_matches_reorder_entries` (single `None` slot gives same sort_orders as `reorder_entries`). Error text for list mismatch must contain `reorder list must contain every entry` so the page's existing refresh path triggers.
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement** in one transaction: validate (entry set equals the type's entries exactly once; group slots are exactly this world+type's groups, each once; at most one `None` slot), then write group `sort_order` (1..n over group slots in order), entries' `group_id` and `sort_order` (1..n over all slots concatenated); return `EntryLayout` using `list_entries(.., Some(type))` and the type's groups.
- [ ] **Step 4: Run** `cargo test --lib` → pass.
- [ ] **Step 5: Commit** `feat(entries): save_entry_layout stores groups, members and order atomically`.

### Task 3: TypeScript surface and pure layout helpers

**Files:** Modify `src/lib/types.ts` (near `EntrySummary`), `src/lib/data/adapter.ts` (~line 89), `src/lib/data/make.ts` (~line 75), `src/lib/world.ts`; Test `src/lib/world.test.ts`.

**Interfaces:**
- Produces (types.ts): `EntrySummary.group_id?: string | null`; `interface EntryGroup { id: string; world_id: string; type: EntryType; name: string; sort_order: number; collapsed: boolean }`; `interface LayoutSlot { group_id: string | null; entry_ids: string[] }`; `interface EntryLayout { entries: EntrySummary[]; groups: EntryGroup[] }`.
- Produces (adapter/make): `listEntryGroups(worldId): Promise<EntryGroup[]>`, `createEntryGroup(worldId, type, name): Promise<EntryGroup>`, `renameEntryGroup(id, name): Promise<EntryGroup>`, `deleteEntryGroup(id): Promise<void>`, `setEntryGroupCollapsed(id, collapsed): Promise<EntryGroup>`, `saveEntryLayout(worldId, type, slots: LayoutSlot[]): Promise<EntryLayout>` mapped to the `*_cmd` names above. (Serde renames `entry_type` → `type` on `EntryGroup`; check the Rust attribute matches.)
- Produces (world.ts): rename the existing `EntryGroup` interface to `TypeSection` (update its two uses) and extend it: `interface TypeSection { type; label; entries: EntrySummary[]; blocks: Block[] }`, `interface Block { group: EntryGroup | null; entries: EntrySummary[] }`. `groupEntries(entries, filterType = 'all', search = '', groups: EntryGroup[] = []): TypeSection[]` — blocks ordered by group `sort_order` then the ungrouped block last; members sorted with the existing `compareEntries`; under a search, blocks with no matches are dropped; `entries` stays the flat concatenation. Also: `layoutOf(section: TypeSection, allGroups: EntryGroup[]): LayoutSlot[]` (every group of the type, empty ones included, then the `null` slot), `moveInLayout(slots, id, delta: -1 | 1): LayoutSlot[] | null` (within its slot only), `dropOnEntry(slots, dragId, targetId): LayoutSlot[] | null` (inserts at target's position in the target's slot, so it can change group), `dropOnGroup(slots, dragId, groupId: string | null): LayoutSlot[] | null` (end of that slot), `moveGroupInLayout(slots, groupId, delta): LayoutSlot[] | null`, `sortSlotsAlpha(slots, byId: Map<string, EntrySummary>): LayoutSlot[]` (A–Z inside each slot, case-insensitive like `compareEntries`' name tiebreak).

- [ ] **Step 1: Write failing tests** in `world.test.ts` for each helper, with concrete data: groups G1(order 1) "Smith", G2(order 2) "Harrow"; entries a,b in G1 (sort_order 1,2), c in G2, d ungrouped → `groupEntries` blocks order `[Smith:[a,b], Harrow:[c], null:[d]]`; search "b" → only Smith:[b]; `moveInLayout` stops at slot edge (returns null), `dropOnEntry(a→c)` moves a into G2 before c; `dropOnGroup(d, G1)` appends; `moveGroupInLayout(G2,-1)` swaps; `sortSlotsAlpha` sorts within slots only; an entry whose `group_id` points at an unknown group is shown ungrouped.
- [ ] **Step 2: Run** `npx vitest run src/lib/world.test.ts` → FAIL.
- [ ] **Step 3: Implement** as specified (pure functions, no mutation of inputs).
- [ ] **Step 4: Run** `npx vitest run && npx svelte-check --tsconfig ./tsconfig.json` → pass (callers of `groupEntries` compile with the default `groups`).
- [ ] **Step 5: Commit** `feat(world): layout helpers and data adapter for entry groups`.

### Task 4: World page UI

**Files:** Modify `src/routes/world/+page.svelte`; Test `src/routes/world/world.page.test.ts`.

**Interfaces:** Consumes Task 3. Produces no new exports.

Behaviour (tests first, mirroring the existing drag/keyboard tests in `world.page.test.ts`, which mock `data`):
- State `groups = $state<EntryGroup[]>([])` loaded in `refresh()` via `data.listEntryGroups`; `sections = groupEntries(entries, filter, search, groups)`.
- Per type heading: a "New group" button → inline name input (Enter creates, Esc cancels) → `data.createEntryGroup`.
- Per block with a group: header row `<h4>` containing a toggle button (`aria-expanded`, saves via `data.setEntryGroupCollapsed`), the name, member count, and buttons "Rename {name}" (inline input), "Delete {name} group" (`confirm`-free: inline "Delete? Members stay" confirm button), "Move {name} up/down" (via `moveGroupInLayout`). The ungrouped block has a header "Ungrouped" only when the type has at least one group. Collapsed blocks hide their `<ul>` but a drop on the header still works.
- Entries: drag onto another entry (`dropOnEntry`) or onto a group header (`dropOnGroup`); Alt+↑/↓ uses `moveInLayout`; each row has `<select aria-label="Move {name} to group">` (options: Ungrouped + the type's groups) visible on row hover/focus-within, calling `dropOnGroup`. All saves go through one `applyLayout(type, slots, movedId?)` that calls `data.saveEntryLayout`, merges the returned `entries`/`groups`, announces "{name} moved to {group|Ungrouped}", refocuses `[data-entry]`, and on error uses the existing `failure()`/`refresh()` path. Reordering stays disabled when `canReorder` is false (menus and header buttons still disabled then).
- "Sort A–Z" saves `sortSlotsAlpha(layoutOf(...))`; it is shown when any entry in the type has a `sort_order`, as now. `clearEntryOrder` is no longer used by the page.

- [ ] **Step 1: Write failing page tests:** `renders groups as headers with members and an ungrouped block`; `new group creates and shows an empty group`; `collapse hides members and persists`; `move to group menu saves the layout and announces`; `dragging an entry onto a group header appends it`; `Alt+ArrowDown stays inside its group`; `rename and delete group (members stay)`; `search shows matches under their group and hides empty groups`; `stale list error refreshes`.
- [ ] **Step 2: Run** `npx vitest run src/routes/world` → FAIL.
- [ ] **Step 3: Implement** in the page (extract a small `GroupHeader.svelte` in `src/lib/components/` if the page exceeds ~450 lines).
- [ ] **Step 4: Run** `npx vitest run && npx svelte-check --tsconfig ./tsconfig.json` → pass.
- [ ] **Step 5: Commit** `feat(world): group entries by hand in the Entries list`.

### Task 5: Web build, docs, end-to-end check

**Files:** Modify `IDEA.md` (schema section: `entry_groups`, `entries.group_id`), `README.md` (architecture/feature line), `CHANGELOG.md`.

- [ ] **Step 1:** Rebuild wasm: `src-tauri/web-tests/build.sh web`, then `src-tauri/web-tests/build.sh nodejs && pnpm test` (runs `wasm.test.ts`) → pass; restart `pnpm dev`.
- [ ] **Step 2:** In the browser (`http://127.0.0.1:1420/world`): create three characters, make "Smith family", move two entries in by drag and by the menu, collapse, reload — layout persists; delete the group — entries remain ungrouped. Also confirm the document no longer scrolls past the app (earlier layout fix) and that a book from before this migration opens with all entries ungrouped.
- [ ] **Step 3:** Run `cargo test --lib` and `npx vitest run` fully → pass. Update docs. Commit `docs: entry groups`.
