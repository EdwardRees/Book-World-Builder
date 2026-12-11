# Chapter dashboard — design

Part 3 of the feedback list (after import formatting and the Read page view).

## Intent

The user wants an Alhora-style chapter dashboard: see every chapter with its word count, a summary of what happens, its status and POV, and open a chapter to edit it. The point is to plan and track the whole book at a glance and jump into chapters quickly.

## Decided with the user

- **Chapter level only.** "Scene status" means chapter status (draft / revising / final). Real per-scene records are out of scope (see Non-goals).
- **Approach A:** a new full-width "Chapters" page under the Write area, one card per chapter, backed by existing chapter fields.
- **Filters** by status and by POV are in the first version.

## What exists today

Each chapter already stores `summary` (shown as `summary_text`), `pov_entry_id`, `location_entry_id`, `status`, and a derived `word_count`. They are edited in the Write page's breakdown panel. `list_chapters` returns only `id, position, kind, number_label, title, word_count, status`, so summary and POV are not in the list the app keeps in memory. No new "what happens" field is needed: the dashboard reuses `summary`.

## Goals

- One page listing all chapters of the active book, in book order, as cards:
  - chapter label and title (reusing `chapterLabel`);
  - word count with a proportional bar (relative to the longest chapter);
  - status chip, changeable in place;
  - POV character name (changeable in place via the existing entry picker);
  - summary text, editable in place.
- A header with the total word count and a count per status.
- Filters: status (All / Draft / Revising / Final) and POV (All / each POV character / No POV). Filters combine and show "N of M chapters".
- Clicking a chapter's title (or a card's Open button) opens it in the Write editor.
- A compact list layout toggle (remembered), same data, one line per chapter.
- Works in the desktop app and the web (WASM) build, with the same data path as everything else.

## Non-goals

- Per-scene records, scene status, or a scene board (possible later part).
- Drag-to-reorder on the dashboard (the Outline keeps this).
- Creating, deleting or renaming chapters here; location and timeline note editing here.
- New database columns or migrations.

## Anti-goals

- Cards that disagree with the Outline or breakdown panel. Both read and write the same fields, and an edit in one shows in the others without reload.
- Losing typed text. A summary edit must not be dropped by switching filters, opening a chapter, or leaving the page quickly.

## Approaches considered

- **A (chosen):** a new Write page, with a small backend addition returning summary and POV in one list. Shared data, no per-chapter loads.
- **B:** enrich the narrow Outline sidebar. Too cramped for summaries; not a dashboard.
- **C:** front end only, fetching each chapter separately. N loads per open; slow on the web build.

## Design

**Data.** Add one backend command, `list_chapter_overview(book_id)`, returning for each chapter in position order: `id, position, kind, number_label, title, word_count, status, summary_text, pov_entry_id`. It is a read-only query over the existing table. It is registered for both the Tauri build and the WASM build the same way `list_chapters` is, and added to the data adapter as `listChapterOverview(bookId)`, with a type `ChapterOverview`. Writes reuse `updateChapterMeta` (status) and `updateChapterBreakdown` (summary, POV).

**Page.** New route `src/routes/chapters/+page.svelte`, registered in `src/lib/nav.ts` under the Write area as "Chapters" ("Every chapter at a glance"). Local state holds the overview rows. Names for POV come from the world's character entries (`listEntries(worldId, 'character')`), which also feed the POV filter options and the in-place picker. A POV whose entry was deleted shows as "No POV" (the column is `ON DELETE SET NULL`).

**Staying consistent.** The manuscript store's chapter list (status, word count) and the open chapter stay the source of truth when they overlap. Saving a status or summary on the dashboard updates the store the same way the breakdown panel does, so the Outline and Write page reflect it. If the active chapter is edited on the dashboard, the Write page sees it when opened (it loads the chapter fresh). Word counts are refreshed when the page is shown.

**Editing.** Summary uses a textarea that saves on blur and after a short idle (debounced), flushing on page leave and before opening a chapter. Status is a select. Failures show an inline notice on the card and keep the typed text.

**Filters and layout.** Filters are client-side over the loaded rows. Filter and layout choices persist in the settings store (like `readMode`), keys chosen by the builder. Empty state: "No chapters match" with a Clear filters button.

**Accessibility.** Cards are a list; the title is a link/button that opens the chapter; the status chip is a labelled select; filters are labelled controls; the "N of M" count is a polite live region.

## Left to the builder

- Card visual styling, using existing theme variables.
- Exact debounce timing, settings key names, and how the bar is scaled.
- Whether the compact list is a CSS variant of the cards or a separate markup.

## Review focus (inputs most likely to bite)

- A book with hundreds of chapters (list performance; no per-card heavy work).
- A chapter with an empty or very long summary; summary text containing markup-like characters (render as plain text).
- A POV entry that was deleted, or a book with no world characters.
- Editing a summary on the dashboard and then opening that same chapter: the editor must show the saved text, not a stale copy.
- Leaving the page mid-edit: the unsaved summary is flushed, not lost.
