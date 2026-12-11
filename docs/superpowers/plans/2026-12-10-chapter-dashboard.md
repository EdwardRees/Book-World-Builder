# Chapter Dashboard Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A "Chapters" page under Write showing every chapter as a card (label/title, word-count bar, status, POV, summary), editable in place, filterable by status and POV, opening a chapter on click.

**Architecture:** One read-only backend command returns summary and POV with the chapter list. A pure helper module holds filtering/bar maths. A new route renders cards or a compact list, saving through the manuscript store so the Outline, breakdown panel and editor stay consistent.

**Tech Stack:** Rust (rusqlite, Tauri + WASM core), Svelte 5 / SvelteKit, vitest + jsdom.

**Spec:** `docs/superpowers/specs/2026-12-10-chapter-dashboard-design.md`

## Global Constraints

- No new database columns or migrations; reuse `chapters.summary`, `pov_entry_id`, `status`, `word_count`.
- Chapter-level only; no scene records, no reorder/create/delete here.
- Summary text is rendered/edited as plain text only (never `{@html}`).
- Every `invoke('x')` in `src/lib/data/make.ts` must be registered in `generate_handler!` in `src-tauri/src/lib.rs` (`commands.test.ts` enforces it, both directions). Register the new command everywhere `list_chapters_cmd` is registered, including any web/WASM dispatch table (grep for `list_chapters_cmd`).
- Saves never drop typed text; a failed save keeps the text and shows an inline error on that card.
- Persisted UI choices go through the settings store the way `readMode` does (`data.setSetting`, failure keeps the in-memory value).

## Review Focus

- Hundreds of chapters: no per-card fetches; filtering is a pure derived list.
- Empty and very long summaries; markup-like text stays literal.
- POV entry deleted or no world characters: shows "No POV", filter still works.
- Edit summary then open that same chapter: the editor shows the saved text.
- Leave the page or edit another card mid-save: nothing is lost (the store's breakdown queue holds ONE pending chapter; a second chapter's queue call replaces it).

---

### Task 1: Backend `list_chapter_overview` and adapter

**Files:**
- Modify: `src-tauri/src/commands/chapters.rs` (struct + fn + test), `src-tauri/src/commands/mod.rs` (cmd wrapper), `src-tauri/src/lib.rs` (register), any WASM/web dispatch found by grepping `list_chapters_cmd`
- Modify: `src/lib/types.ts`, `src/lib/data/adapter.ts`, `src/lib/data/make.ts`
- Test: Rust unit test in `chapters.rs`; `src/lib/data/commands.test.ts` (add to an "includes the chapter overview command" case)

**Interfaces:**
- Produces (Rust): `pub struct ChapterOverview { #[serde(flatten)] pub summary: ChapterSummary, pub summary_text: Option<String>, pub pov_entry_id: Option<String> }` and `pub fn list_chapter_overview(conn: &Connection, book_id: &str) -> DbResult<Vec<ChapterOverview>>` ordered by position; command `list_chapter_overview_cmd(db, book_id)`.
- Produces (TS): `interface ChapterOverview extends ChapterSummary { summary_text: string | null; pov_entry_id: string | null }`; adapter `listChapterOverview(bookId: string): Promise<ChapterOverview[]>` invoking `'list_chapter_overview_cmd'`.

- [ ] **Step 1: Failing Rust test** `list_chapter_overview_returns_summary_and_pov_in_order`: create two chapters in a book (existing test helpers in `chapters.rs`), set summary and POV on the second via `update_chapter_breakdown`, assert order by position, `summary_text == Some(..)`, `pov_entry_id == Some(..)`, first chapter has `None`/`None`, and `word_count`/`status` match `list_chapters`.
- [ ] **Step 2:** Run `cargo test -p <crate> list_chapter_overview` (from `src-tauri`); expect FAIL (not defined).
- [ ] **Step 3: Implement** the struct (serialise like `Chapter`, which already flattens `summary`) and the function with one `SELECT {SUMMARY_COLS}, summary, pov_entry_id FROM chapters WHERE book_id=?1 ORDER BY position`. Add the `_cmd` wrapper, register it, and add to the adapter, types and `make.ts`.
- [ ] **Step 4: TS test** in `commands.test.ts`: `registered.has('list_chapter_overview_cmd')`. Run `pnpm vitest run src/lib/data/commands.test.ts` and `cargo test`; expect PASS. If a WASM-side test (`web/wasm.test.ts`) lists commands, add the overview call there following `listChapters`.
- [ ] **Step 5: Commit** `feat(chapters): list chapter overview with summary and POV`.

---

### Task 2: Pure helpers, store method and persisted choices

**Files:**
- Create: `src/lib/chapterDashboard.ts`, `src/lib/chapterDashboard.test.ts`
- Modify: `src/lib/stores/manuscript.svelte.ts` (+ `manuscript.test.ts`), `src/lib/stores/settings.svelte.ts` (+ `settings.test.ts`)

**Interfaces:**
- Produces in `chapterDashboard.ts`:
  - `type StatusFilter = 'all' | ChapterStatus`; `type PovFilter = 'all' | 'none' | string` (entry id)
  - `filterChapters(rows: ChapterOverview[], status: StatusFilter, pov: PovFilter): ChapterOverview[]` (combined AND; `'none'` = `pov_entry_id` null or not in `knownPovIds` when supplied as optional 4th arg `knownPovIds?: Set<string>`)
  - `barPercent(words: number, maxWords: number): number` (0–100, rounded, 0 when `maxWords <= 0`)
  - `parseLayout(v: string | undefined): 'cards' | 'list'` (default `'cards'`), `parseStatusFilter`, `parsePovFilter` (invalid → `'all'`)
- Produces in `manuscript` store: `async commitBreakdown(id: string, patch: BreakdownUpdate): Promise<void>` = `await flushBreakdown(); queueBreakdown(id, patch, 0)`-style then `await flushBreakdown()`, so a different chapter's pending patch is flushed first and never replaced.
- Produces in `settings`: `chaptersLayout`, `chaptersStatus`, `chaptersPov` states (defaults `'cards'`, `'all'`, `'all'`), loaded from keys `chapters_layout`, `chapters_status`, `chapters_pov`, with `setChaptersLayout/Status/Pov` following `setReadMode` (failed save keeps in-memory value).

- [ ] **Step 1: Failing tests (names and assertions):**
  - `filterChapters` — status only; pov only; both combined; `'none'` matches null POV and an id missing from `knownPovIds`; `'all','all'` returns all rows unchanged in order.
  - `barPercent` — `(50,200)=25`, `(0,0)=0`, `(300,200)=100` (clamped), negative → 0.
  - parse helpers — garbage/undefined fall back to defaults.
  - `manuscript.commitBreakdown` — with a pending patch for chapter A, calling `commitBreakdown('B', {summary:'x'})` results in `updateChapterBreakdown` called for A (its patch) THEN for B, and the current chapter's `summary_text` updates when B is current.
  - settings — defaults, load from stored values, setter persists and a rejecting `setSetting` keeps the in-memory value (mirror the `readMode` tests, including the weak-test lesson: reset state in `beforeEach`).
- [ ] **Step 2:** Run the new tests; expect FAIL.
- [ ] **Step 3: Implement** the helpers, the store method and the settings fields. Keep `queueBreakdown` unchanged.
- [ ] **Step 4:** Run the files' tests and `pnpm check`; expect PASS, 0 errors.
- [ ] **Step 5: Commit** `feat(chapters): dashboard helpers, commitBreakdown and remembered filters`.

---

### Task 3: The Chapters page

**Files:**
- Create: `src/routes/chapters/+page.svelte`, `src/routes/chapters/chapters.page.test.ts`
- Modify: `src/lib/nav.ts` (add `{ href: '/chapters', label: 'Chapters', description: 'Every chapter at a glance' }` to the Write area, right after Write; update any nav test that enumerates pages), `src/lib/data/index.ts` mocks only if tests need them

**Interfaces:**
- Consumes: Task 1 `data.listChapterOverview`, Task 2 helpers/`commitBreakdown`/settings, existing `manuscript.chapters/updateMeta/open/flush`, `chapterLabel`, `statusCounts` and `totalWords` from `$lib/progress`, `data.listEntries(worldId,'character')`, `EntryPicker` (reuse for POV) or a labelled `<select>` of characters if the picker is awkward in a card (builder's call).
- Behaviour:
  - On mount and when `manuscript.book` changes: load overview rows and characters; show "Loading…" and an inline `role="alert"` error on failure; ignore stale responses after a book change.
  - Header: total words (`totalWords`), per-status counts (`statusCounts`), "N of M chapters" in a polite live region, status filter and POV filter (labelled selects; POV options = characters used as POV plus "No POV"), layout toggle (radio group "Layout": Cards / List). Filter/layout choices via settings (Task 2).
  - Card: `chapterLabel` + title as a button/link that commits any pending edit then `manuscript.open(id)` then `goto('/write')`; word count with a bar (`barPercent` against the longest chapter, `role="img"` or `aria-hidden` plus visible number); status `<select>` (draft/revising/final) calling `manuscript.updateMeta(id,{status})` and updating the local row; POV control; summary `<textarea>` plain text, saving on blur and after ~700 ms idle via `manuscript.commitBreakdown`, updating the local row optimistically, and on failure restoring nothing and showing an inline error on that card while keeping the typed text.
  - Unsaved edits flush on `onDestroy`/before opening a chapter (`await manuscript.flushBreakdown()` plus pending local summary commit).
  - Empty states: no chapters → "No chapters yet"; filters match none → "No chapters match" + Clear filters button.
  - Compact list layout: same data, one row per chapter, summary shown read-only, truncated to one line; list rows keep the status and POV controls and the title button. Summary editing is a cards-layout feature.

- [ ] **Step 1: Failing tests** (`chapters.page.test.ts`; mock `$lib/data` like `read.page.test.ts`):
  - renders a card per chapter with label/title, word count and the summary text; summary containing `<b>x</b>` renders literally (no element created).
  - status filter and POV filter reduce the cards and update "N of M"; "No chapters match" + Clear restores all.
  - changing a card's status calls `updateChapterMeta(id,{status})` and the Outline-facing `manuscript.chapters` reflects it.
  - typing a summary and blurring calls `updateChapterBreakdown(id,{summary})`; editing card B right after A (before any timer) saves A then B (A's text is not lost).
  - clicking a title opens that chapter (`manuscript.open` called with id, `goto('/write')`), and the pending summary is saved before it.
  - a rejected `updateChapterBreakdown` keeps the typed text and shows an alert on that card.
  - a POV id missing from the characters list shows "No POV".
  - `listChapterOverview` rejecting shows `role="alert"`; a slow first response after a book switch is ignored.
  - layout toggle switches to list and calls `setChaptersLayout`.
- [ ] **Step 2:** Run `pnpm vitest run src/routes/chapters`; expect FAIL.
- [ ] **Step 3: Implement** the route and nav entry per the behaviour list. Reuse theme CSS variables; match existing page layout conventions (see `src/routes/progress/+page.svelte`).
- [ ] **Step 4:** Run the route tests, `pnpm test`, `pnpm check`; expect all pass, 0 errors.
- [ ] **Step 5: Commit** `feat(chapters): chapter dashboard page`.

---

### Task 4: Cross-view consistency, docs

**Files:**
- Modify: `src/routes/chapters/chapters.page.test.ts`, `CHANGELOG.md`, `README.md`

- [ ] **Step 1: Failing test** `editing a summary here is what the Write page breakdown shows`: with `manuscript.current` set to chapter X, committing a summary on the dashboard updates `manuscript.current.summary_text` and the Outline-visible status (`manuscript.chapters`) without reload; and opening chapter X afterwards (store `open` → `getChapter` mock returning the saved summary) shows the saved text.
- [ ] **Step 2:** Run; expect FAIL only if wiring is missing, otherwise passes immediately — then verify the test can fail by temporarily making `commitBreakdown` skip the flush (revert after).
- [ ] **Step 3:** Add a CHANGELOG entry and one README bullet for the Chapters page (cards/list, status and POV filters, edit summary/status/POV in place, click to open). Say plainly it was checked by automated tests only, not yet in a real window.
- [ ] **Step 4:** Run `pnpm test`, `pnpm check`, `cargo test` (from `src-tauri`); report counts. List for a human to eyeball: card layout at narrow widths, long summaries, hundreds of chapters, dark theme, keyboard use of the filters.
- [ ] **Step 5: Commit** `docs: note the chapter dashboard`.
