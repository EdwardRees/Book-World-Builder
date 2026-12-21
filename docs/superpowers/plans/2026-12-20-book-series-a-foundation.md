# Book Series — Plan A: Foundation (standalone books, shelf of worlds, delete)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every new book is its own world; the shelf shows all worlds (series and standalone books); a series can be named; a standalone book can be deleted with its world. Plans B (join/combine) and C (leave) build on this.

**Architecture:** `worlds` stays the container. Migration `0017` adds `worlds.is_series`. `books.rs` gains `list_shelf`, `create_standalone_book`, `name_series`; `delete_book` learns to delete a world's last book (with its world). The active world remains derived from the active book; the frontend resets world-scoped state when the world changes.

**Tech Stack:** Rust (rusqlite, `wf_commands!`, also built to wasm), SvelteKit/Svelte 5, vitest.

**Spec:** `docs/superpowers/specs/2026-12-20-book-series-design.md`

## Global Constraints

- One entity lives in exactly one world; no cross-world references; no syncing copies.
- Existing data upgrades without a rename; migration `0017` sets `is_series=1` only for worlds that already have 2+ books. Existing one-book worlds stay standalone.
- "Series" = a world with 2+ books or `is_series=1`. A world named "My World" (or empty) is displayed as "Untitled series".
- Deleting a standalone book deletes its whole world; the confirm text says so and lists counts. If it was the last book in the database, `ensure_default_book` creates a blank one.
- Every command is declared once in `wf_commands!` (`src-tauri/src/commands/mod.rs`), listed in `generate_handler!` (`src-tauri/src/lib.rs`), mapped in `src/lib/data/make.ts`; a test fails if they disagree. Commands must not take `dir`/`path`/`dest_path` arguments unless they are genuinely desktop-only (`WEB_UNSUPPORTED`), because those make a command unavailable on web.
- Backup before destructive steps: desktop writes a `safety-<timestamp>.zip` via `safety_backup_cmd` (desktop-only, in `WEB_UNSUPPORTED`). Web has no zip backup; it relies on the single transaction and the confirm dialog links to the Backup page. **Flag this web deviation to the user at the end.**
- No migration may change existing rows other than `is_series`.

## Review Focus

- Deleting a standalone book that is the active book: active falls to a book in another world; if none, a fresh blank book exists afterward.
- Deleting the only book in the database leaves a usable app (no empty-state crash on `/home`, `/world`).
- `ensure_default_book` with several worlds: picks deterministically (oldest world, then `series_order`), never a random standalone book.
- A series name that is empty, whitespace, or over 80 chars is rejected/trimmed; "My World" displays as "Untitled series".
- Switching the active book to one in another world shows that world's entries, not stale ones from the previous world (World page, search, boards).
- An upgraded database at `user_version` 16 with one world and 3 books shows one series of 3 after migration.

---

## File Structure

- Create `src-tauri/src/db/migrations/0017_series.sql`.
- Modify `src-tauri/src/db/mod.rs` (register), `src-tauri/src/commands/books.rs` (shelf, standalone create, name, delete, default-book ordering) with Rust tests in the same file, `src-tauri/src/commands/chapters.rs` (`ensure_default_book`), `src-tauri/src/commands/mod.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/dispatch.rs` tests if they list commands.
- Modify `src/lib/types.ts`, `src/lib/data/adapter.ts`, `src/lib/data/make.ts`, `src/lib/data/wasm.ts` (no-op safety backup).
- Modify `src/lib/bookshelf.ts` (+ `bookshelf.test.ts`), `src/lib/stores/manuscript.svelte.ts`, `src/lib/components/{BookShelf,BookManager,BookSwitcher}.svelte`, `src/routes/home/+page.svelte`.
- Modify `IDEA.md`, `README.md`, `CHANGELOG.md`, `docs/superpowers/specs/2026-12-10-bookshelf-home-design.md`.

### Task 1: Migration 0017 `is_series`

**Files:** Create `src-tauri/src/db/migrations/0017_series.sql`; modify `src-tauri/src/db/mod.rs`; test in `src-tauri/src/db/mod.rs` tests module (follow how 0016's migration test builds an old DB).

**Interfaces:** Produces column `worlds.is_series INTEGER NOT NULL DEFAULT 0`.

- [ ] **Step 1: Write failing test `migration_0017_flags_multi_book_worlds`:** build a DB at `user_version` 16 with world W1 (3 books) and W2 (1 book), migrate, assert `is_series` is 1 for W1 and 0 for W2, and that no other column of any row changed.
- [ ] **Step 2: Run** `cd src-tauri && cargo test migration_0017` → FAIL (no such column).
- [ ] **Step 3: Add `("0017_series", include_str!("migrations/0017_series.sql"))` to `MIGRATIONS`; SQL: `ALTER TABLE worlds ADD COLUMN is_series ...; UPDATE worlds SET is_series=1 WHERE (SELECT count(*) FROM books WHERE world_id=worlds.id) >= 2;`**
- [ ] **Step 4: Run** the test → PASS. Also run `cargo test db::` (the all-migrations and web-restore tests must still pass).
- [ ] **Step 5: Commit** `feat(db): worlds.is_series`.

### Task 2: Shelf query, standalone create, name series

**Files:** Modify `src-tauri/src/commands/books.rs` (+ its tests).

**Interfaces:** Produces
- `pub struct ShelfWorld { world_id: String, name: String, is_series: bool, books: Vec<BookSummary> }` (serde, `world_id` snake_case like `BookSummary`).
- `pub fn list_shelf(conn: &Connection) -> DbResult<Vec<ShelfWorld>>` — worlds ordered by `worlds.created_at, worlds.id`; books by `series_order, created_at, id`; `is_series` is `worlds.is_series = 1 OR book count >= 2`.
- `pub fn create_standalone_book(conn: &Connection, title: &str, subtitle: Option<String>, author: Option<String>) -> DbResult<BookInfo>` — new world named after the trimmed title (title required, same validation as `create_book`), `is_series=0`, book `series_order=1`, a `book_styles` row like `ensure_default_book`, language and trim size copied from the active book when one exists (else `'en'`, `'5x8'`).
- `pub fn name_series(conn: &Connection, world_id: &str, name: &str) -> DbResult<ShelfWorld>` — trims, rejects empty or >80 chars, sets `worlds.name` and `is_series=1`.

- [ ] **Step 1: Write failing tests:** `shelf_lists_every_world_in_creation_order`; `standalone_book_gets_its_own_world` (second `create_standalone_book` yields a different `world_id`, and `list_books` of each world has exactly one book); `name_series_validates_and_flags` (empty/blank/81 chars → `DbError::Invalid`; success sets `is_series` true on a one-book world); `existing_create_book_still_adds_to_the_same_world`.
- [ ] **Step 2: Run** `cargo test books::` → FAIL.
- [ ] **Step 3: Implement** the three functions in the same style as `create_book`; one transaction each.
- [ ] **Step 4: Run** → PASS. **Step 5: Commit** `feat(books): shelf of worlds, standalone books, series names`.

### Task 3: Default book ordering and world-aware delete

**Files:** Modify `src-tauri/src/commands/chapters.rs` (`ensure_default_book`), `src-tauri/src/commands/books.rs` (`delete_book`, `DeleteImpact`).

**Interfaces:** `DeleteImpact` gains `world_deleted: bool`, `entry_count: i64`; `delete_book(conn, book_id, confirm) -> DbResult<DeleteBookReport>` keeps its signature. `DeleteBookReport.books` is the *deleted book's former world's* remaining books (empty when the world was deleted); `active` is a valid `BookInfo` afterwards.

- [ ] **Step 1: Write failing tests:** `default_book_is_oldest_world_then_series_order`; `deleting_a_standalone_book_deletes_its_world` (world row, entries, maps, assets of that world all gone; other world untouched); `deleting_active_standalone_book_falls_back_to_another_world`; `deleting_the_only_book_in_the_database_leaves_a_blank_default`; `deleting_one_book_of_a_series_keeps_the_world_and_renumbers` (unchanged behaviour); `confirm_false_still_rejected`.
- [ ] **Step 2: Run** `cargo test books::` → FAIL.
- [ ] **Step 3: Implement.** `ensure_default_book` orders by `worlds.created_at, worlds.id, b.series_order, b.created_at, b.id`; its created world is named after the book title ("Untitled Book"). In `delete_book`, when the world has one book: delete the world row (FK cascade removes everything; verify `entries_fts`/`chapters_fts`/`facts_fts` rows for the world are gone and delete them explicitly if triggers do not cover cascades), set `world_deleted`, compute `entry_count` before deleting. Active fallback: when the deleted book was active and its world is gone, pick the first book of `list_shelf` order, else let `active_book` create the default.
- [ ] **Step 4: Run** → PASS (and the existing delete tests). **Step 5: Commit** `feat(books): delete a standalone book with its world`.

### Task 4: Commands, safety backup, TS surface

**Files:** Modify `src-tauri/src/commands/mod.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/backup/mod.rs`, `src/lib/types.ts`, `src/lib/data/adapter.ts`, `src/lib/data/make.ts`, `src/lib/data/wasm.ts`.

**Interfaces:** Produces commands `list_shelf_cmd(db)`, `create_standalone_book_cmd(db, title, subtitle, author)`, `name_series_cmd(db, world_id, name)`, `safety_backup_cmd(db, dir) -> DbResult<()>` (desktop-only; add to `WEB_UNSUPPORTED`; writes `safety-<UTC timestamp>.zip` in `backups_dir` using `create_backup(.., "safety")`; it is never rotated away by the automatic-backup pruning — confirm `classify` leaves the name alone, add a test beside the rotation test). TS: `ShelfWorld` type; `data.listShelf()`, `data.createStandaloneBook(title, subtitle?, author?)`, `data.nameSeries(worldId, name)`, `data.safetyBackup(): Promise<void>` (wasm adapter resolves immediately).

- [ ] **Step 1: Write failing tests:** the existing "every command declared and listed" test must fail until the new names are in `generate_handler!`; Rust test `safety_backup_is_kept_by_rotation`; a `dispatch.rs` JSON test calling `list_shelf_cmd` and `name_series_cmd` through `dispatch`; a TS test in `src/lib/data/make.test.ts` (create if absent) asserting each new adapter method calls the matching command name with camelCase args.
- [ ] **Step 2: Run** `cargo test` and `npx vitest run src/lib/data` → FAIL.
- [ ] **Step 3: Declare** the commands in `wf_commands!` and `generate_handler!`; implement TS surface.
- [ ] **Step 4: Run** → PASS; `npm run check`. **Step 5: Commit** `feat: series commands and safety backup`.

### Task 5: Pure shelf helpers and world-aware store

**Files:** Modify `src/lib/bookshelf.ts` (+ test), `src/lib/stores/manuscript.svelte.ts`.

**Interfaces:** Produces in `bookshelf.ts`:
- `type ShelfItem = { kind: 'series'; worldId: string; name: string; books: BookSummary[] } | { kind: 'book'; worldId: string; book: BookSummary }`
- `shelfItems(shelf: ShelfWorld[]): ShelfItem[]` — series when `is_series`; others as single books; order preserved.
- `seriesDisplayName(name: string): string` — `'Untitled series'` for empty/whitespace/`'My World'`.
Store: `manuscript.shelf: ShelfWorld[]`, `manuscript.refreshShelf()`, `manuscript.createStandalone(title, subtitle?, author?)`, and `manuscript.setActive(bookId)` must, when the new book's `world_id` differs from the current one, bump `manuscript.worldEpoch` (a number) so world-scoped pages reload.

- [ ] **Step 1: Write failing tests** in `bookshelf.test.ts`: `shelfItems groups series and keeps standalone books single`; `seriesDisplayName maps My World and blanks`.
- [ ] **Step 2: Run** `npx vitest run src/lib/bookshelf.test.ts` → FAIL. **Step 3: Implement.**
- [ ] **Step 4: Audit** (a grep, then fix): every `$effect`/`onMount` in `src/routes/**` and `src/lib/stores/**` that loads data using `world_id` must re-run on a world change (key it on `worldId`, as `src/routes/world/+page.svelte` already does) — list each one you changed in the commit message. Add a vitest for the store: switching to a book of another world increments `worldEpoch`; same world does not.
- [ ] **Step 5: Run** vitest → PASS. **Step 6: Commit** `feat: world-aware manuscript store`.

### Task 6: Shelf, Manage, Switcher, delete dialog

**Files:** Modify `src/lib/components/{BookShelf,BookManager,BookSwitcher}.svelte`, `src/routes/home/+page.svelte`, page tests next to them (follow `src/routes/world/world.page.test.ts` for how Svelte pages are tested).

**Interfaces:** Consumes `shelfItems`, `seriesDisplayName`, `manuscript.shelf`, `data.safetyBackup`, `data.nameSeries`, `data.deleteBook`.

- [ ] **Step 1: Write failing page tests:** shelf renders a series as a labelled group with its books in story order and a standalone book alone; "+" slot calls `createStandalone`; a standalone book's menu has "Start new series with this book" which opens a name field and calls `nameSeries` then shows the series group; Manage view lists the same grouping; delete on a standalone book shows text containing "deletes the whole world" and the entry count, calls `safetyBackup` before `deleteBook`, and after confirming the shelf no longer shows it; the switcher lists books of all worlds grouped by series.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement** the UI (keep the existing spine/cover styling; keyboard accessible menus; announce via existing `announce()`). "Add book to this series" calls the existing `createBook(worldId, ..)`.
- [ ] **Step 4: Run** `npx vitest run` and `npm run check` → PASS. **Step 5: Commit** `feat: shelf shows series and standalone books`.

### Task 7: Docs and wasm size

- [ ] Update `IDEA.md` (worlds/is_series, schema), `README.md` (data model, series), `CHANGELOG.md`, mark the bookshelf spec's "no multi-world" non-goal superseded by this spec. Rebuild wasm the way `WEB.md` says and run `npm run check:wasm-size`. Run the full suites (`cargo test`, `npx vitest run`, `npm run check`) and commit `docs: series foundation`.
