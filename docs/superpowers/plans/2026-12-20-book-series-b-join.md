# Book Series — Plan B: Join a series / Combine books

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A standalone book can join an existing series, or combine with another standalone book into a new series, with a per-character review of matches. Requires Plan A.

**Architecture:** New module `src-tauri/src/commands/series.rs`. `preview_join` finds candidate matches; `join_series` runs one transaction that moves the book, re-points every world-scoped row of the old world to the target world (generically, from `sqlite_master`), applies the writer's merge choices, rebuilds search rows, and deletes the emptied world.

**Tech Stack:** Rust (rusqlite, `wf_commands!`, wasm), SvelteKit/Svelte 5, vitest.

**Spec:** `docs/superpowers/specs/2026-12-20-book-series-design.md`

## Global Constraints

- Only a standalone book (its world has exactly one book) can join; the target is a different world: an existing series, or another standalone book ("Combine with <title>", which requires a new series name and sets `is_series=1`).
- Nothing merges unless the writer chooses it; default for every match is "keep separate". Matches: same `entries.type` and equal name-or-alias, case-insensitive.
- Merge keeps the series entry's name, summary, fields, image and group. The incoming `body` is appended under a divider line `From <book title>`; differing incoming summary/fields text is appended there too. The incoming entry's per-book states are kept.
- A joined book goes to the end of the series; in Combine, the acted-on book goes first (`series_order` 1, the other 2).
- Join is one transaction; any failure rolls everything back. Desktop calls `data.safetyBackup()` first (Plan A); web relies on the transaction.
- Commands take no `dir`/`path` arguments.

## Unique-rule decisions (schema-forced; do not leave to taste)

- `entries UNIQUE(world_id, slug)`: a moved entry whose slug exists in the target gets `slug-2`, `slug-3`, … and a `slug_redirects(world_id, old_slug)` row for the old slug (check the redirect PK too).
- `tags UNIQUE(world_id, name COLLATE NOCASE)`: fold into the target's tag, re-point `entry_tags` (ignore duplicates).
- `glossary_terms UNIQUE(world_id, term)`: on clash the incoming term is renamed `term (<book title>)`.
- `calendars` default index: the incoming default calendar is demoted (`is_default=0`).
- `audit_dismissals`, `view_layouts` (composite PKs): `INSERT OR IGNORE` semantics, target's rows win.
- `entries.sort_order`: moved entries are appended after the target's last entry of the same type.
- `sibling_links CHECK a<b`: re-normalise pairs after any entry-id re-point.
- Search: `entries_fts_au` and `chapters_fts_au` do not fire on a `world_id` change, so rebuild `entries_fts` rows (including aliases text) for all moved entries and `chapters_fts.world_id` for the moved book's chapters; `facts_fts` already fires.

- Size budget (user decision): the web wasm must stay within `WASM_GZIP_BUDGET` (1,800,000 gzip bytes, `scripts/web-lib.mjs`); headroom was ~44 KB at the start of this plan. After Task 2 and again after Task 3, rebuild wasm (see WEB.md; `src-tauri/web-tests/build.sh web`, wasm-bindgen CLI may be under `~/.dx/tools`) and run `npm run check:wasm-size`. If over budget: first try `opt-level = "z"` for `[profile.web]` and measure, and if still over **stop and ask the user** — never raise the budget without asking.

## Review Focus

- (Task 0) Deleting a world removes its image files from `assets/` on desktop and never removes a file still referenced by any `assets` row of any world; a missing file or unreadable dir never fails the delete.

- Both books have a "Mara" and the writer keeps them separate: no constraint error, two Maras, slug suffixed, old links still resolve.
- Merge when both Maras are in relationships/families with each other's circles: duplicates collapse, no dangling ids, `sibling_links` still ordered.
- Join fails halfway (forced error in a test hook): nothing changed.
- A book whose world has maps, assets, glossary, calendars, boards, facts, saved layouts: all move; **no row in any table with a `world_id` column keeps the old world id.**
- Search finds the joined book's chapters and entries by world afterward.
- Joining a book that is already in a series, or into its own world, is refused with a plain message.
- Combine with an empty or >80-char series name is refused.

---

## File Structure

- Create `src-tauri/src/commands/series.rs` (+ tests module); register `pub mod series;` in `commands/mod.rs`.
- Modify `commands/mod.rs`, `src-tauri/src/lib.rs` (commands), `src/lib/types.ts`, `src/lib/data/{adapter,make}.ts`.
- Create `src/lib/joinReview.ts` (+ test) pure helpers; `src/lib/components/JoinSeriesDialog.svelte` (+ test); modify `BookShelf.svelte`, `BookManager.svelte` menus.
- Docs: `IDEA.md`, `README.md`, `CHANGELOG.md`.

### Task 0: Remove orphaned image files after a world is deleted (desktop)

Carried over from Plan A's final review: deleting a world cascades `assets` rows but leaves the files under the app data `assets/` dir (see `src-tauri/src/commands/assets.rs` ~L107, 201-235, `delete_asset` ~L376-389), and every later backup copies them.

**Files:** Modify `src-tauri/src/commands/assets.rs` (+ tests), `commands/mod.rs`, `src-tauri/src/lib.rs`, `WEB_UNSUPPORTED` list, `src/lib/data/{adapter,make,wasm}.ts`, `src/routes/home/+page.svelte` (call after a delete whose report says the world was deleted) (+ its test), `WEB.md` table.

**Interfaces:** Produces `pub fn purge_orphan_assets(conn: &Connection, assets_dir: &Path) -> DbResult<PurgeReport>` where `PurgeReport { removed: usize, kept: usize }` — removes files in `assets_dir` that no `assets` row (any world) references, ignoring non-asset files and subfolders the app doesn't own, never failing on a missing/unreadable file (counted, not raised); desktop-only `purge_orphan_assets_cmd(db, dir) -> DbResult<PurgeReport>` (in `WEB_UNSUPPORTED`; the `dir` arg already makes it needs-OS); TS `data.purgeOrphanAssets(): Promise<void>` (wasm adapter resolves immediately). Use the same file-naming rules the asset commands use to map a row to its file (read `assets.rs`; do not guess).

- [ ] **Step 1: Write failing tests:** `purge_removes_only_unreferenced_files` (two worlds, delete one world via `delete_book`, purge removes exactly its files, the other world's files remain); `purge_ignores_unknown_files_and_missing_dir`; `purge_never_fails_on_one_unreadable_file`; a home page test: after deleting a standalone book (impact `world_deleted`) the page calls `purgeOrphanAssets` after `deleteBook`, and a rejection from it shows no error that blocks the shelf refresh; a `make.test.ts` mapping test.
- [ ] **Step 2: Run** `cd src-tauri && cargo test assets::` and `npx vitest run src/routes/home src/lib/data` → FAIL.
- [ ] **Step 3: Implement** the function, command (declared in `wf_commands!`, `generate_handler!`, `WEB_UNSUPPORTED`; update the needs-OS count test), TS surface and the home call.
- [ ] **Step 4: Run** the above plus full `cargo test`, `npx vitest run` (only the 6 pre-existing failing files: BoardCanvas, PanZoomCanvas, sceneBreakSize, boards.page, family.page, graph.page), `npm run check` → PASS. **Step 5: Commit** `fix: remove orphaned image files after a world is deleted`.

### Task 1: Preview

**Interfaces:** Produces in `series.rs`:
- `pub struct MatchCandidate { incoming_id: String, incoming_name: String, entry_type: String, series_id: String, series_name: String }`
- `pub struct JoinPreview { book_id: String, target_world_id: String, target_is_standalone: bool, matches: Vec<MatchCandidate>, moving_entries: i64 }`
- `pub fn preview_join(conn: &Connection, book_id: &str, target_world_id: &str) -> DbResult<JoinPreview>` — validates (book's world has one book; target exists and differs). One match per incoming entry (best = exact name match before alias match; ties by oldest series entry).

- [ ] **Step 1: Write failing tests:** `preview_finds_matches_by_name_and_alias_case_insensitively`; `preview_ignores_other_types`; `preview_refuses_a_book_that_is_in_a_series`; `preview_refuses_own_world`.
- [ ] **Step 2: Run** `cd src-tauri && cargo test series::` → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS. **Step 5: Commit** `feat(series): preview a join`.

### Task 2: Move without merges (keep separate)

**Interfaces:** Produces
- `pub struct JoinChoice { incoming_id: String, merge_into: Option<String> }`
- `pub fn join_series(conn: &Connection, book_id: &str, target_world_id: &str, choices: &[JoinChoice], new_series_name: Option<String>) -> DbResult<ShelfWorld>`
- private `fn world_scoped_tables(conn) -> DbResult<Vec<String>>` — every table with a `world_id` column, read from `sqlite_master` + `pragma_table_info`, excluding `books`, FTS virtual tables and shadow tables.

- [ ] **Step 1: Write failing tests:** `join_moves_every_world_scoped_row` (seed rows in every table found by `world_scoped_tables`, using a fixture helper; after join assert zero rows with the old world id in any of them and that the old world row is gone); `keep_separate_suffixes_slug_and_adds_redirect`; `tags_fold_and_entry_tags_follow`; `glossary_clash_is_renamed`; `incoming_default_calendar_is_demoted`; `view_layouts_and_dismissals_target_wins`; `moved_entries_append_to_sort_order`; `search_finds_moved_chapters_and_entries_in_new_world`; `joined_book_goes_last_and_combine_puts_it_first`; `combine_requires_a_valid_name_and_sets_is_series`; `join_rolls_back_on_failure` (inject failure via a test-only closure or by pre-creating a conflicting row that the code cannot resolve).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** in one `unchecked_transaction`: update `books.world_id/series_order`; for each table in `world_scoped_tables` apply the unique-rule above, else `UPDATE <t> SET world_id=target WHERE world_id=old`; rebuild FTS rows; delete the old world.
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** `feat(series): join a book into a series`.

### Task 3: Merge choices

- [ ] **Step 1: Write failing tests:** `merge_appends_body_and_keeps_series_fields`; `merge_folds_aliases_and_tags`; `merge_repoints_every_entry_reference` (find all FK columns referencing `entries(id)` through `pragma_foreign_key_list`, seed a row in each, assert none still points at the merged-away id); `merge_collapses_duplicate_relationships_and_links`; `merge_keeps_incoming_book_states`; `merge_renormalises_sibling_links`; `merge_choice_with_an_entry_of_another_type_or_world_is_refused`.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** inside `join_series` after the move: for each choice with `merge_into`, validate (same type, target-world entry, incoming belongs to moved world), `UPDATE OR IGNORE` every FK column referencing `entries(id)` from the incoming id to the series id, re-normalise `sibling_links`, fold aliases/tags, append body text, reindex the survivor (`entries::reindex_entry`), delete the incoming entry (rows left by ignored duplicates cascade or null out).
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** `feat(series): merge matched characters on join`.

### Task 4: Commands and TS surface

**Interfaces:** `preview_join_cmd(db, book_id, target_world_id)`, `join_series_cmd(db, book_id, target_world_id, choices: Vec<JoinChoice>, new_series_name: Option<String>)`; TS `data.previewJoin(bookId, targetWorldId)`, `data.joinSeries(bookId, targetWorldId, choices, newSeriesName?)`.

- [ ] Failing tests: the all-commands-listed test, a `dispatch` JSON round trip for both, a `make.test.ts` argument-mapping test. Implement, run `cargo test`, `npx vitest run src/lib/data`, `npm run check`. Commit `feat: join series commands`.

### Task 5: Review helpers and dialog

**Interfaces:** `joinReview.ts`: `defaultChoices(preview: JoinPreview): JoinChoice[]` (all keep-separate), `setMerge(choices, incomingId, seriesId | null): JoinChoice[]`, `joinTargets(shelf: ShelfWorld[], bookId: string): { worldId: string; label: string; standalone: boolean }[]` (series by name via `seriesDisplayName`; standalone as `Combine with <title>`; excludes the book's own world).

- [ ] **Step 1: Write failing tests** for the three helpers and for the dialog: step 1 picker lists targets; choosing a standalone target shows a required series-name field; the review step lists matches with Keep separate (selected) / Merge radios; confirming calls `safetyBackup` then `joinSeries` with the chosen choices; keyboard-operable; errors from the command are shown, nothing closes.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** `JoinSeriesDialog.svelte` and add "Join a series…" to the book menu on shelf and Manage view (standalone books only); after success refresh the shelf and keep the book active.
- [ ] **Step 4: Run** `npx vitest run` and `npm run check`. **Step 5: Commit** `feat: join series dialog`.

### Task 6: Docs and wasm

- [ ] Update `IDEA.md`, `README.md`, `CHANGELOG.md`; rebuild wasm per `WEB.md`, `npm run check:wasm-size`; run all suites; commit `docs: join a series`.
