# Deferred Fixes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Clear the small deferred items left over from parts 3 (Chapters page), 4 (bookshelf home) and 5 (graph): first the behaviour fixes, then the tidy-ups.

**Architecture:** No new features, no backend change except where an item says so. Each behavioural fix gets a test that fails before the fix. Items name the symptom and the expected behaviour; the implementer finds the code.

**Tech Stack:** Svelte 5, TypeScript, Vitest (jsdom), Rust (only if an item says so).

**Spec:** the part designs in `docs/superpowers/specs/2026-12-10-chapter-dashboard-design.md`, `…-bookshelf-home-design.md`, `…-graph-cleanup-design.md`. These items refine those designs; where an item and a design differ, the item wins.

## Global Constraints

- No new features, no new settings, no DB migrations. Existing behaviour not named below must not change; existing tests must keep passing (an existing test may change only where its assertion encodes the old behaviour of a named item; say so in the report).
- Every behaviour fix: write the test first, see it fail for the stated reason, then fix. A test that cannot fail without the fix is a defect.
- Keep accessibility: nothing may become mouse-only; keep roles, labels and live regions.
- Commit trailer: `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Never commit `.superpowers/`.
- Run `pnpm test` and `pnpm check` (and `cargo test` if Rust changed) once before each commit; all must stay clean.

## Review Focus

- A failed save on the Chapters page for one card must not put an alert on another card; a save that succeeds afterwards clears it.
- Leaving the Chapters page with an unsaved edit that fails to save must say so somewhere the user will see it.
- Graph: a node added by a slider/filter change must appear near the existing picture, not stacked with other new nodes at the corner.
- Home: a book that never loads must leave the user a way forward.
- Graph: hovering one entry while another has keyboard focus must not hide the focused entry's labels.

---

### Task 1: Behaviour fixes

**Files (find the exact code):**
- Chapters: `src/routes/chapters/+page.svelte`, `src/lib/stores/manuscript.svelte.ts` (`breakdownRejected`, `commitBreakdown`), tests `src/routes/chapters/chapters.page.test.ts`, `chapters.consistency.test.ts`
- Home: `src/routes/home/+page.svelte`, `src/routes/home/home.shelf.test.ts`
- Graph: `src/routes/graph/+page.svelte`, `src/lib/graph.ts`, `src/routes/graph/graph.page.test.ts`, `src/lib/graph.test.ts`

**Items (each is one test + one fix):**

1. **False card alert (Chapters).** The cards share one `manuscript.breakdownRejected` counter, so a rejected save for chapter A can put the "save failed" alert on chapter B. Make the alert belong to the chapter whose save failed (for example the store records the id of the rejected chapter, or `commitBreakdown` returns/records per-id failure; keep `commitBreakdown` never-throwing). Test: two chapters, reject a save on A, assert only A's card shows the alert and B's does not; then a successful save of A clears A's alert.
2. **Silent leave-page save failure (Chapters).** When the page is left (or the book switches) and the flush of a pending edit fails, the user is told nothing. Surface it where it will be seen after navigating (the app's existing notice/toast mechanism if one exists — check `src/lib` for one; otherwise a `role="alert"` message on the Chapters page next time it is shown is NOT sufficient, because the user has left). If no global notice mechanism exists, rule: keep the unsaved edit and show the alert the next time Chapters opens ("Your last edit to *Title* could not be saved: …" with the edit text so it is not lost). Test the chosen behaviour.
3. **Focus loss when a filter removes the edited card (Chapters).** When an in-place edit changes a chapter so a status/POV filter no longer shows it, keyboard focus is lost to the page body. After the card disappears, move focus to the next card's first control, else the previous, else the filter bar. Test with a filter set and an edit that removes the card.
4. **Previous book's rows after a book switch (Chapters).** On a book switch the old book's rows stay visible while the flush/reload runs. Clear (or visibly mark as loading) the rows as soon as the book id changes. Test: switch the book mock and assert the old titles are gone before the new rows arrive.
5. **Manage radio cannot be re-picked after "+" (Home).** After "+" shows Manage for the visit only (`forceManage`), picking Manage in the toggle does nothing because it is already checked, so it can never be saved as the launch view. Make picking Manage while forced save it (call `chooseView('manage')` on `click`/`change` of the already-checked radio too, or equivalent). Test: "+", then click the Manage radio, assert `setHomeView('manage')` was called.
6. **"Loading…" dead end (Home).** If the book never loads (`manuscript.book` stays null after settings load) the page shows only "Loading…". After settings have loaded and there is no book, show the Manage view (which can create/open a book) instead of the shelf wait. Keep the shelf waiting while the book is genuinely loading only if the store exposes a loading flag; otherwise rule: show Manage when `settings.loaded && !manuscript.book`. Test both.
7. **New graph nodes start stacked at the origin (Graph).** On the incremental path of `buildLayout`, nodes not seen before start at (0,0), all stacked. Seed each new node at the position of an already-placed neighbour (offset by a small deterministic amount, for example a spiral step by its index) or at the layout centre (450,300) when it has none. Deterministic, no `Math.random`. Test (pure function in `graph.ts` or page test): add three new nodes via a filter/slider change and assert their starting positions are distinct and within a radius of 120 of a placed neighbour or the centre.
8. **Hover vs keyboard focus clobber (Graph).** One `hoverId` serves both; `pointerleave` clears a keyboard-focused entry's labels and Tab clears a hovered entry's. Use two states (`hoverId`, `kbdId`) and show labels for either. Test: focus node A by keyboard, hover then leave B, assert A's edges keep their `showlabel` class; hover B, Tab to A, assert both show.

- [ ] **Step 1:** Write all eight tests; run the three affected test dirs (`pnpm vitest run src/routes/chapters src/routes/home src/routes/graph src/lib/graph.test.ts`); expect the eight new ones to FAIL for the stated reasons.
- [ ] **Step 2:** Implement the fixes.
- [ ] **Step 3:** Run the focused tests (expect PASS), then `pnpm test` and `pnpm check`.
- [ ] **Step 4: Commit** — `fix: deferred behaviour fixes for chapters, home and graph`.

---

### Task 2: Tidy-ups

**Files:** as named per item.

1. **Test helper location.** Move `src/lib/components/BookShelfHarness.test-helper.svelte` to `src/lib/testing/` (rename to match that folder's convention) and fix its imports in `BookShelf.test.ts`.
2. **Redundant colour parsing.** `src/lib/bookshelf.ts` `spineColors` has redundant `parseColor`/`toHex` handling: remove what is provably unused; `bookshelf.test.ts` must still pass unchanged.
3. **Weak focus assertion.** In `home.shelf.test.ts` the focus assertion after "+" could pass if BookManager auto-focuses on its own. Make it fail in that case (assert focus lands on `#new-book-title` because of the "+" action, e.g. by first asserting nothing focused it before the click, or by mounting Manage directly and showing it does not take focus).
4. **Dead variable.** Remove the unused `filtered` variable in the Chapters page.
5. **Unused `computeLayout` and stray indent (Graph).** If `computeLayout` in `graph.ts` is only used by tests, remove it and port its tests to `bestLayout` with `attempts: 1`; fix the stray extra indent on `const fitGraph = …` in the graph page and move the "first show, and on the Fit button" comment next to it.
6. **`as any` in graph test.** Replace the `as any` near the "no worse than a single attempt" area of `graph.test.ts` (or wherever it now sits) with a typed helper.
7. **Fragile selector.** In `graph.page.test.ts` replace the `[role=application]` query with a selector scoped to the graph canvas (for example the canvas's own test id or aria-label).
8. **tauri-stub.** Add `list_chapter_overview_cmd` to `site/tools/tauri-stub.js` returning chapter overview rows shaped like `ChapterOverview` in `src/lib/types.ts` for the demo data it already has (check how the file stubs `list_chapters_cmd`/similar and mirror it).

- [ ] **Step 1:** Make the changes; item 3 follows the TDD rule (show it can fail).
- [ ] **Step 2:** `pnpm test` and `pnpm check`; expect the same test counts as before (±moved tests) and no errors.
- [ ] **Step 3: Commit** — `chore: deferred tidy-ups`.

---

### Task 3: Docs

- [ ] **Step 1:** Add one short CHANGELOG paragraph under Unreleased naming the user-visible fixes (per-card save alerts, kept unsaved edit message, focus after filtering, shelf/Manage fixes, new graph entries placed near neighbours, labels staying with the keyboard-focused entry). Honest: automated tests only. No README change unless a README sentence is now wrong.
- [ ] **Step 2:** `pnpm test`, `pnpm check`; **Commit** — `docs: changelog for deferred fixes`.
