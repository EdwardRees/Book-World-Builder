# Read: Book view and Reference view (paged) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Read tab shows the current chapter as book pages (trim size, margins, font, indents) in two switchable modes: Book view (pages only) and Reference view (pages plus name highlights, filter and character panel).

**Architecture:** A presentational `PageStrip` lays its child out as CSS columns (one column = one page text area, tiled sheet background, as the Print preview does) and handles page navigation. The existing `ReadView` editor DOM is the child, so ProseMirror mention decorations keep working. Pure helpers in `readerPages.ts` compute geometry, page counts and scroll positions. The Read route loads the book layout, owns the mode switch (remembered in app settings) and shows or hides the Reference controls.

**Tech Stack:** Svelte 5, TipTap 3, vitest/jsdom; no new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-10-read-page-view-design.md`

## Global Constraints

- No new dependencies; must work in the desktop app and the web (WASM) build.
- Highlights stay ProseMirror decorations in the one editor DOM; the text is never rendered a second time.
- Layout numbers come from `BookLayoutSettings` (via `getBookLayout`), fonts only through `fontCss`, lengths through `mmToPx`; no raw strings into style attributes.
- Paragraph indents/spacing come from the part-1 `ParagraphFormat` extension and `bookStyle.paraDefaultsCss` (variables `--para-*`); fallbacks are the book's own `paragraph_style` (indent 1.5em or gap 0.8em, as `previewMetrics` in `bookLayout.ts`).
- Pages use the active app theme's colours (`--bg` sheet, `--fg` text) on a neutral surround; highlights must stay readable on them.
- Page breaks are approximate (CSS columns); page-width/page-height values equal the book trim size at 96 CSS px per inch.
- Existing Read behaviour must keep working in Reference view: highlight toggle, "Only" filter, legend, "Characters in this chapter" panel, name click and Enter/Space activation, focus returning to the clicked name when the panel closes.
- Book view default; the mode is remembered per device in app settings key `read_mode` (`'book' | 'reference'`).
- Accessibility: mode control is a labelled radio group; page indicator is a live region; pages area is keyboard-focusable; arrow keys / PageUp / PageDown turn pages.
- Tests: `pnpm vitest run <file>`; before each commit `pnpm test` and `pnpm check` pass.

## Review Focus

- Empty chapter: one page, indicator "Page 1 of 1", no crash, Next page disabled.
- Layout fails to load or the book has no saved style: unsaved defaults still page; if loading throws, Read falls back to the old unpaged column with a notice (never a blank screen).
- Switching modes keeps the chapter and the current page; switching chapters resets to page 1.
- A highlighted name that wraps across a column (page) break stays clickable and keyboard-activatable.
- Window resize or late font loading changes the page count: the indicator updates and the current page is clamped, not left past the end.

---

### Task 1: Reader geometry helpers

**Files:**
- Create: `src/lib/readerPages.ts`, `src/lib/readerPages.test.ts`
- Modify: `src/lib/printPreview.ts` (export a shared sheet-background helper), keep `src/lib/printPreview.test.ts` passing unchanged

**Interfaces:**
- Produces, in `readerPages.ts`:
  ```ts
  export interface ReaderGeometry { pageW: number; pageH: number; side: number; top: number; bottom: number; textW: number; textH: number; gap: number } // CSS px
  export type ReadMode = 'book' | 'reference';
  export const READ_ZOOMS: readonly number[]; // percent steps, 50..150
  export function readerGeometry(s: BookLayoutSettings): ReaderGeometry; // side = average of inner/outer margin; gap = 2 * side
  export function bodyCss(s: BookLayoutSettings): string; // font-family (fontCss), font-size px (pt*96/72), line-height, --book-indent, --book-gap
  export function pageStride(g: ReaderGeometry): number; // textW + gap
  export function pageCountFor(scrollWidth: number, g: ReaderGeometry): number; // >= 1
  export function pageFromScroll(scrollLeft: number, g: ReaderGeometry): number; // 0-based
  export function scrollForPage(page: number, g: ReaderGeometry): number;
  export function clampPage(page: number, pages: number): number;
  export function fitZoom(viewportHeightPx: number, g: ReaderGeometry): number; // percent, clamped 25..150
  export function parseReadMode(v: string | undefined | null): ReadMode; // anything but 'reference' is 'book'
  ```
- Produces, in `printPreview.ts`: `export function sheetBackground(pageW: number, pageH: number, paper = '#fff'): string` (the tiled sheet `background-image`/`size`/`repeat`/`position` declarations the Print preview uses today, with `paper` as the sheet colour), used by `previewStyle` with identical output for the default `#fff`.

- [ ] **Step 1: Write failing tests** in `readerPages.test.ts` (use a trade-size settings object: 152×229 mm, margins inner 20/outer 15/top 18/bottom 20 mm, font 11pt, line 1.4): `readerGeometry` gives `pageW = mmToPx(152)`, `side = mmToPx(17.5)`, `gap = 2*side`, `textW = pageW - 2*side`; `pageCountFor(0, g) === 1`; for `scrollWidth = 3*textW + 2*gap` it is 3; `pageCountFor(NaN, g) === 1`; `scrollForPage(2, g) === 2*pageStride(g)` and `pageFromScroll` inverts it (including mid-page values rounding to nearest); `clampPage(9, 3) === 2`, `clampPage(-1, 3) === 0`, `clampPage(0, 0) === 0`; `bodyCss` contains `font-size:14.67px`-equivalent (11pt → `14.67px` to 2 dp) and `--book-indent:1.5em` for `paragraph_style: 'indent'`, `--book-gap:0.8em` for `'spaced'` (and 0 for the other); an unknown font name yields the `serif` stack; `fitZoom` clamps; `parseReadMode('reference') === 'reference'`, `parseReadMode('x') === 'book'`, `parseReadMode(undefined) === 'book'`. In `printPreview.test.ts` add a test that `sheetBackground(w,h)` appears inside `previewStyle(...)` output, and that `sheetBackground(w,h,'var(--bg)')` contains `var(--bg)` and not `#fff`.
- [ ] **Step 2: Run** `pnpm vitest run src/lib/readerPages.test.ts src/lib/printPreview.test.ts` — expect FAIL (module/export missing).
- [ ] **Step 3: Implement** the interfaces above. Reuse `mmToPx`, `STRIP_PX` and `ZOOMS` from `printPreview.ts` and `trimSize`/`fontCss` from `bookLayout.ts`; non-finite inputs are treated as 0. Extract `sheetBackground` from `previewStyle` without changing its output.
- [ ] **Step 4: Run** the same command — PASS; `pnpm vitest run src/lib` for the print preview regression.
- [ ] **Step 5: Commit** `git add src/lib/readerPages.ts src/lib/readerPages.test.ts src/lib/printPreview.ts src/lib/printPreview.test.ts && git commit -m "feat(read): page geometry helpers"`

### Task 2: Remember the read mode

**Files:**
- Modify: `src/lib/stores/settings.svelte.ts`, `src/lib/stores/settings.test.ts`

**Interfaces:**
- Consumes: `parseReadMode`, `ReadMode` (Task 1).
- Produces: `settings.readMode: ReadMode` (default `'book'`), loaded from key `read_mode` in `load()`; `settings.setReadMode(m: ReadMode): Promise<void>` (updates immediately, persists with `data.setSetting('read_mode', m)`, keeps the in-memory value if persisting throws, as `setNavCollapsed` does).

- [ ] **Step 1: Write failing tests** following the existing style in `settings.test.ts`: load with `{ read_mode: 'reference' }` gives `'reference'`; missing or junk gives `'book'`; `setReadMode('reference')` calls `setSetting('read_mode', 'reference')`; a rejecting `setSetting` leaves `readMode` set.
- [ ] **Step 2: Run** `pnpm vitest run src/lib/stores/settings.test.ts` — FAIL.
- [ ] **Step 3: Implement** the property and method.
- [ ] **Step 4: Run** the same command — PASS.
- [ ] **Step 5: Commit** `feat(read): remember the read mode`

### Task 3: PageStrip component

**Files:**
- Create: `src/lib/components/PageStrip.svelte`, `src/lib/components/PageStrip.test.ts`

**Interfaces:**
- Consumes: `ReaderGeometry`, `pageCountFor`, `pageFromScroll`, `scrollForPage`, `clampPage`, `sheetBackground` (Tasks 1).
- Produces: `PageStrip` props `{ geometry: ReaderGeometry; zoom: number /* percent */; label: string; page?: number /* $bindable, 0-based */; pages?: number /* $bindable, >=1 */; children: Snippet }`. Renders a focusable region (`role="region"`, `aria-label={label}`, `tabindex="0"`) containing the sheet strip (tiled background from `sheetBackground(pageW, pageH, 'var(--bg)')` so the sheets use the active theme's page colour and text uses `--fg`, a text box of `textW` × `textH` with `column-width: textW`, `column-gap: gap`, `column-fill: auto`, the children inside), plus Previous page / Next page buttons and a live-region indicator `Page {page+1} of {pages}`. Keys on the region: ArrowRight/PageDown next page, ArrowLeft/PageUp previous, Home/End first/last. Page count is recomputed with a `ResizeObserver` and when `document.fonts.ready` resolves, from the text box's `scrollWidth`; `page` is clamped when the count shrinks. Scrolling by the user updates `page` (nearest page).

- [ ] **Step 1: Write failing tests** (jsdom has no layout, so define `scrollWidth`/`clientWidth` on the text box element via `Object.defineProperty` before triggering the recompute; stub `ResizeObserver`): with scrollWidth for 3 pages the indicator reads "Page 1 of 3"; clicking Next sets "Page 2 of 3" and calls `scrollTo`/sets `scrollLeft` to `scrollForPage(1, g)` on the viewport; Previous disabled on page 1, Next disabled on the last page; ArrowRight/ArrowLeft/PageDown/PageUp/Home/End on the region move the page; shrinking scrollWidth to one page clamps `page` to 0 and the indicator reads "Page 1 of 1"; empty content (scrollWidth 0) reads "Page 1 of 1" and both buttons are disabled; the region has the given aria-label and `tabindex="0"`; indicator has `aria-live="polite"`.
- [ ] **Step 2: Run** `pnpm vitest run src/lib/components/PageStrip.test.ts` — FAIL.
- [ ] **Step 3: Implement** the component. Zoom is applied with CSS `zoom` on the sheet strip (as the Print preview does) so `scrollForPage` multiplies by `zoom/100`; keep that conversion in one place and test it with zoom 150. Page-turn scrolling uses `scroll-snap-type: x mandatory` on the viewport with `scroll-snap-align: start` on a pseudo-sized per-page marker or equivalent. Use only existing theme CSS variables for chrome (`--surface`, `--divider`, `--fg`, `--muted`).
- [ ] **Step 4: Run** the same command — PASS; `pnpm check`.
- [ ] **Step 5: Commit** `feat(read): page strip with page navigation`

### Task 4: ReadView lays out as pages with part-1 formatting

**Files:**
- Modify: `src/lib/components/ReadView.svelte`
- Create: `src/lib/components/ReadView.test.ts`

**Interfaces:**
- Consumes: `ParagraphFormat` extension and `bookStyle.paraDefaultsCss` (part 1), `bodyCss` (Task 1).
- Produces: `ReadView` gains optional props `paged?: boolean` (default false), `bodyStyle?: string` (the `bodyCss(layout)` string), `heading?: string | null` (chapter title shown as the first element when paged). When `paged`, the reader has no padding and no 42rem max width, applies `bodyStyle` plus `bookStyle.paraDefaultsCss` as the root style, and body paragraphs use `margin: var(--para-space-before,0) var(--para-indent-right,0) var(--para-space-after, var(--book-gap,0)) var(--para-indent-left,0); text-indent: var(--para-indent-first, var(--book-indent,0)); line-height: var(--para-line-height, inherit); text-align: var(--para-align, start)` (the same variable names the chapter editor uses). The `ParagraphFormat` extension is registered in every mode so node attrs render. When paged, images (`.wf-image img`) get `max-height` equal to the text box height via `max-height: 100%` of a column, and `.wf-image, .letter, .text-thread, .scene-break` get `break-inside: avoid`. Unpaged mode keeps today's look.

- [ ] **Step 1: Write failing tests** (real TipTap in jsdom; mock `$lib/data` and `$lib/assets` like `import.page.test.ts` does): content with a paragraph `{ attrs: { indentFirst: 36, spaceAfter: 12 } }` renders `text-indent: 36pt` and `margin-bottom: 12pt` inline; a paragraph with no attrs renders no inline style and the reader root carries the `bodyStyle` custom properties when `paged`; `heading="Chapter 1. The Ferry"` renders an `h1` with that text before the prose only when `paged` and non-empty; mention highlighting still works with `mentions.enabled=true` (a known alias gets `.mention[data-entry-id]`) and clicking it calls `onmention`; with `enabled=false` no `.mention` elements exist; Enter/Space on a focused mention calls `onmention`.
- [ ] **Step 2: Run** `pnpm vitest run src/lib/components/ReadView.test.ts` — FAIL.
- [ ] **Step 3: Implement**: register `ParagraphFormat`; add the props and the paged CSS; render the heading only when `paged && heading`. Do not change mention handling.
- [ ] **Step 4: Run** the same command — PASS; `pnpm test` and `pnpm check`.
- [ ] **Step 5: Commit** `feat(read): paged ReadView honouring paragraph formatting`

### Task 5: Read route with Book view and Reference view

**Files:**
- Modify: `src/routes/read/+page.svelte`
- Create: `src/routes/read/read.page.test.ts`

**Interfaces:**
- Consumes: `PageStrip`, `ReadView` (paged props), `readerGeometry`, `bodyCss`, `fitZoom`, `READ_ZOOMS`, `settings.readMode`/`setReadMode`, `data.getBookLayout`, `chapterLabel`.
- Produces: the Read page: a mode control (radio group labelled "Read as" with "Book view" and "Reference view"), a zoom select ("Fit" plus `READ_ZOOMS`), the chapter Previous/Next/picker (unchanged), and in Reference view the existing bar controls (Highlight names, Only, legend) and the right-hand "Characters and details" panel. In Book view the highlight controls, legend and panel are not rendered, and `mentions.enabled` is false with `filterEntryId` null. Both modes render `ReadView` (paged) inside `PageStrip`. The layout is loaded with `data.getBookLayout(manuscript.book.book_id)` when the book is known; if it rejects, the page shows a notice and falls back to the previous unpaged column (`ReadView` without `paged`).

- [ ] **Step 1: Write failing tests** (mock `data`, `manuscript`, `settings` like `home.page.test.ts`; mock `getBookLayout` to return a trade-size `BookLayoutSettings`): default is Book view with `settings.readMode = 'book'` — the "Highlight names" checkbox, the legend and the "Characters and details" panel are absent, and the page strip region exists; choosing "Reference view" calls `settings.setReadMode('reference')` and shows the checkbox, legend and panel; in Reference view clicking a highlighted name opens `CharacterPanel` and closing it returns focus to that name; switching modes does not remount the strip (page and chapter unchanged: assert the same region element and that `manuscript.open` was not called); a rejected `getBookLayout` shows a notice with `role="alert"` and still renders the chapter text unpaged; changing chapter (`manuscript.version` bump) resets the indicator to "Page 1 of …"; the radio group has an accessible name and both radios are keyboard reachable.
- [ ] **Step 2: Run** `pnpm vitest run src/routes/read` — FAIL.
- [ ] **Step 3: Implement** the page. Keep the `{#key manuscript.version}` remount only around the chapter content, not around the mode switch. The heading passed to `ReadView` is `chapterLabel(manuscript.current)`; remove the standalone `<h1>` outside the strip. Fit zoom is computed from the pages area height with `fitZoom` and recomputed on resize.
- [ ] **Step 4: Run** `pnpm vitest run src/routes/read` — PASS; `pnpm test` and `pnpm check`.
- [ ] **Step 5: Commit** `feat(read): Book view and Reference view`

### Task 6: End-to-end formatting check, docs and manual pass

**Files:**
- Modify: `CHANGELOG.md`, `README.md` (Read section), `src/routes/read/read.page.test.ts`

- [ ] **Step 1: Write failing test:** a chapter whose content carries `indentFirst: 36` and a book layout with `para_defaults: { indentFirst: 18 }` renders, in both modes, the first paragraph with `text-indent: 36pt` and an unformatted paragraph picking up `--para-indent-first: 18pt` from the root; Book view and Reference view render identical paragraph geometry styles (compare the computed inline style strings of the same paragraph in both modes).
- [ ] **Step 2: Run** `pnpm vitest run src/routes/read` — FAIL or, if wiring from Tasks 4-5 already satisfies it, prove it can fail by temporarily dropping `paraDefaultsCss` from the root style, then restore.
- [ ] **Step 3: Wire any missing plumbing;** add an Unreleased CHANGELOG entry (page view in two modes, indents kept, approximate page breaks) and one README line in the Read section.
- [ ] **Step 4: Run** `cd src-tauri && cargo test` (unchanged), `pnpm test`, `pnpm check`, and `pnpm check:wasm-size` — all pass. Manually open Read in `pnpm tauri dev` (or the web build) for a book with imported chapters and confirm: pages at trim size, indents like the source, arrow keys turn pages, Reference view highlights names across a page break, switching modes keeps the page, a dark theme keeps highlights readable. (An agent without a GUI skips the manual step and says so.)
- [ ] **Step 5: Commit** `docs: note Read page view; add read formatting test`
