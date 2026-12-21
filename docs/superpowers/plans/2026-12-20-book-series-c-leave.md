# Book Series — Plan C: Leave a series

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A book in a series can leave and become standalone, taking copies of the characters it uses; the series keeps everything. Requires Plans A and B.

**Architecture:** `series::leave_series` computes the book's *closure* (entries it uses and the rows connecting them), creates a new world, copies the closure with fresh ids and an id map, remaps the leaving book's own references to the copies, nulls series rows that point at the departing chapters, and rebuilds mentions and search rows.

**Tech Stack:** Rust (rusqlite, `wf_commands!`, wasm), SvelteKit/Svelte 5, vitest.

**Spec:** `docs/superpowers/specs/2026-12-20-book-series-design.md`

## Global Constraints

- Allowed only when the world has 2+ books. Originals always stay in the series; leaving never deletes anything and never changes `is_series` on the series left behind. The new world has `is_series=0`, is named after the book's title, and the book is `series_order` 1 there. The series' remaining books are renumbered 1..n.
- Used entries = entries the book mentions (from `mentions` joined to its chapters), is POV or location of, or has an `entry_book_states` row for. Compute this **before** moving anything.
- Copied with them: aliases, tags (tag rows recreated in the new world), group (recreated, same name and order), image asset; relationships, memberships, family links, sibling links and partnerships where **both** ends are copied; timeline events and facts tied to the book's chapters or only to copied entries. Maps, glossary terms, calendars and templates are copied if the book references them, otherwise stay. Rows linking to an uncopied entry are not copied; body-text wiki links to uncopied entries become plain text.
- Remap in the leaving book: `chapters.pov_entry_id`, `location_entry_id`, `entry_book_states.entry_id` → copies. Rebuild `mentions` with the scanner (`mentions` module), do not copy rows.
- Series rows whose `start_chapter_id`/`end_chapter_id`/`reveal_chapter_id` pointed at the departing chapters are nulled using the same rules as `delete_book`; the copies' equivalents keep the chapter ids.
- One transaction; desktop calls `data.safetyBackup()` first. Commands take no `dir`/`path` arguments.

## Review Focus

- A used entry related to an unused entry: the relationship is not copied, nothing dangles on either side.
- The leaving book was the POV of chapters whose POV entry also belongs to another book: copy exists in the new world; series entry untouched.
- Relationship bounds in the series referencing the departing chapters become open-ended, not broken.
- Leaving the series when it has exactly 2 books: both end up usable; the series stays a series only if `is_series=1`.
- Search and mentions work in both worlds afterward; the two worlds share no ids.
- Group names with the same name in the series and in the copy do not collide.

---

## File Structure

- Modify `src-tauri/src/commands/series.rs` (+ tests), `commands/mod.rs`, `src-tauri/src/lib.rs`.
- Modify `src/lib/types.ts`, `src/lib/data/{adapter,make}.ts`; `src/lib/components/{BookShelf,BookManager}.svelte` menus; create `src/lib/components/LeaveSeriesDialog.svelte` (+ test).
- Docs: `IDEA.md`, `README.md`, `CHANGELOG.md`.

### Task 1: Closure

**Interfaces:** `pub struct LeaveClosure { entry_ids: Vec<String>, relationship_ids: Vec<String>, … one Vec per copied row kind }` and `pub fn leave_closure(conn: &Connection, book_id: &str) -> DbResult<LeaveClosure>` (read-only; validates the world has 2+ books).

- [ ] **Step 1: Write failing tests:** `closure_includes_mentioned_pov_location_and_stated_entries`; `closure_excludes_entries_only_other_books_use`; `closure_keeps_only_links_with_both_ends_inside`; `closure_refuses_the_only_book_of_a_world`.
- [ ] **Step 2: Run** `cd src-tauri && cargo test series::leave` → FAIL. **Step 3: Implement.** **Step 4: PASS.** **Step 5: Commit** `feat(series): compute what a leaving book uses`.

### Task 2: Copy and remap

**Interfaces:** `pub fn leave_series(conn: &Connection, book_id: &str) -> DbResult<ShelfWorld>` returning the **new** standalone world's shelf entry.

- [ ] **Step 1: Write failing tests:** `leave_copies_the_closure_into_a_new_world_with_new_ids`; `leaving_book_references_point_at_copies`; `series_keeps_all_originals`; `series_rows_bound_to_departing_chapters_are_open_ended`; `mentions_rebuilt_in_new_world`; `search_works_in_both_worlds`; `leave_renumbers_remaining_books`; `leave_rolls_back_on_failure`; a world-agnostic invariant test: after leave, for every FK between world-scoped tables, both ends share a `world_id` (enumerate through `pragma_foreign_key_list`).
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** with an old-id→new-id map (`new_id()`), copying parents before children; unique clashes cannot occur because the world is new, but group `sort_order` and entry `sort_order` are preserved.
- [ ] **Step 4: PASS.** **Step 5: Commit** `feat(series): leave a series`.

### Task 3: Command, TS, dialog

**Interfaces:** `leave_series_cmd(db, book_id) -> DbResult<ShelfWorld>`; `data.leaveSeries(bookId)`.

- [ ] **Step 1: Write failing tests:** command-list test, dispatch round trip, `make.test.ts` mapping, and a dialog page test: text explains "A copy of the characters this book uses goes with it. The series keeps its own"; confirm calls `safetyBackup` then `leaveSeries`; shelf then shows the book standalone and still active.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** the command, the adapter method and `LeaveSeriesDialog.svelte`; add "Leave series…" to the menus of books in series with 2+ books.
- [ ] **Step 4: Run** `cargo test`, `npx vitest run`, `npm run check` → PASS. **Step 5: Commit** `feat: leave series dialog`.

### Task 4: Docs and wasm

- [ ] Update `IDEA.md`, `README.md`, `CHANGELOG.md`; rebuild wasm per `WEB.md`, `npm run check:wasm-size`; run all suites; commit `docs: leave a series`.
