# Scene-Break Image Size Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let the author resize a scene-break image ornament (drag handle, number field, keyboard), per break or as the book default, honoured in the editor, Read page, print, Word, ODT and EPUB.

**Architecture:** A size is an integer percent (10–100) of the text width. A scene-break node gets an optional `size` attribute; the book default is `book_styles.config.scene_break.size`. Pure helpers (TS and Rust) turn a size plus the picture's proportions into a width and height with a height cap; every output uses those helpers. "No size" keeps today's fixed rendering exactly.

**Tech Stack:** Svelte 5, TipTap, TypeScript, Vitest (jsdom), Rust (docx/odt/epub exporters, book style validation).

**Spec:** `docs/superpowers/specs/2026-12-12-ornament-size-design.md`

## Global Constraints

- Size = whole number 10–100, percent of the text width, aspect ratio kept; height capped at one third of the text height. Absent/null size = existing fixed rendering, unchanged (editor/Read CSS `max-height: 2.5em; max-width: 60%`, Word/ODT 914 400 × 365 760 EMU / 1 in × 0.4 in max box, EPUB `max-height: 2.5em`).
- Effective size = the break's own `size`, else the book default `scene_break.size`, else none. Applies only when the break's effective style is the image ornament with a usable asset.
- No DB migration. The book default lives in `book_styles.config` (`scene_break` object; keys replaced as a whole by `update_book_style`, so a style/asset change must carry the existing `size` along). Invalid sizes are rejected on save with a message; an invalid stored/old node attribute (string, NaN, 0, over 100) is ignored (treated as none), never crashes.
- Not mouse-only: the number fields and the handle's keyboard control are required.
- Ordinary Image blocks, imports and a forced page-break node are out of scope.
- Commit trailer: `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Never commit `.superpowers/`. Run `pnpm test`, `pnpm check` and (when Rust changed) `cargo test` before each commit.

## Review Focus

- Size 10 and 100 on a very tall and a very wide picture: width never exceeds the text width, height never exceeds a third of the text height, aspect ratio preserved.
- No size anywhere → output identical to today in every format (a test per exporter pins the old extent).
- Changing the book default's style or image must not drop its size; clearing the size (`null`) must remove it; the break's own size must beat the default.
- A glyph or fleuron break (no image) ignores any size.
- An old/corrupt `size` attribute (`"big"`, 0, 500, 12.5) renders as no size in the editor and every exporter.
- One drag is one undo step; a drag under a few pixels changes nothing; arrow keys on the handle clamp at 10 and 100.

---

### Task 1: Data, validation and pure size helpers

**Files:**
- Create: `src/lib/ornament.ts`, `src/lib/ornament.test.ts`
- Modify: `src-tauri/src/commands/books.rs` (`validate_known`), `src-tauri/src/export/mod.rs` (`ExportBook`), `src/lib/types.ts` (`BookStyle.scene_break`), `src/lib/stores/bookStyle.svelte.ts`, `src/lib/editor/extensions/sceneBreak.ts` (attribute only)
- Test: `src/lib/stores/bookStyle.test.ts` (find the existing store test), Rust tests in `books.rs`

**Interfaces:**
- Produces (TS, `src/lib/ornament.ts`): `ORNAMENT_MIN = 10`, `ORNAMENT_MAX = 100`; `cleanSize(v: unknown): number | null` (an integer 10–100, else null; `12.5`, strings, NaN, 0, 500 → null); `effectiveSize(own: unknown, bookDefault: unknown): number | null` (own if valid, else default if valid, else null); `ornamentBox(size: number, aspect: number, textW: number, textH: number): { w: number; h: number }` — `w = textW*size/100`, `h = w/aspect`; if `h > textH/3` then `h = textH/3` and `w = h*aspect`; aspect = picture width/height (≤0 or non-finite treated as 1).
- Produces (Rust): `scene_break.size` validated in `validate_known`: absent/null ok; whole number 10–100 ok; anything else → `Invalid("scene_break.size must be a whole number from 10 to 100")`. `ExportBook` gets `scene_break_size: Option<u32>` filled from config (invalid or out-of-range → None) next to `scene_break_asset`.
- Produces (store): `bookStyle.sceneBreak` gains `size: number | null`; `setSceneBreak(style, assetId)` keeps the existing size in the patch; new `bookStyle.setSceneBreakSize(size: number | null)` patches `scene_break: { style, asset_id, size }` from current values (null removes the key from the object).
- Produces (node): scene-break node attribute `size` (default null; parseHTML from `data-size` via `cleanSize`; renderHTML adds `data-size` when valid).

- [ ] **Step 1: Write failing tests.** TS: `cleanSize` cases (10, 100, 55 ok; 9, 101, 12.5, "40", null, NaN, undefined → null); `effectiveSize` precedence (own beats default; invalid own falls to default; both invalid → null); `ornamentBox`: 50% of a 400×600 text box for a square picture → 200×200 (cap 200: ok); 100% for a square → width 400 but cap 200 so 200×200; a 1:5 tall picture at 10% → w 40,h 200 capped to 200 (equal) and at 50% → capped h=200,w=40; a 5:1 wide picture at 100% → 400×80; aspect 0 → treated as 1. Store: setSceneBreak(style,id) keeps `size`; setSceneBreakSize(40) then (null) removes it; `sceneBreak.size` reflects config (invalid config value → null). Rust: validate accepts 10, 100, null/absent; rejects 9, 101, 12.5, "40", true; `ExportBook` builder yields `Some(40)` for 40 and `None` for 500/"x".
- [ ] **Step 2:** Run `pnpm vitest run src/lib/ornament.test.ts src/lib/stores` and `cargo test books` — expect FAIL.
- [ ] **Step 3:** Implement. The node attribute is added without any rendering change in this task.
- [ ] **Step 4:** Tests pass; full `pnpm test`, `pnpm check`, `cargo test`.
- [ ] **Step 5: Commit** — `feat(ornament): size data, validation and sizing helpers`.

---

### Task 2: Exports honour the size

**Files:**
- Modify: `src-tauri/src/export/docx.rs` (`scene_break`, around the `drawing(..., 914_400, 365_760)` call, and the `Some("sceneBreak")` arm that reads node attrs), `src-tauri/src/export/odt.rs` (its scene-break frame), `src-tauri/src/export/epub.rs` (`<img class="ornament">` and the `img.ornament` CSS), `src-tauri/src/export/mod.rs`
- Test: the exporters' existing test modules

**Interfaces:**
- Consumes: Task 1's `ExportBook.scene_break_size`; node attr `size` read from the chapter JSON like `style`/`assetId` are.
- Produces: Rust `fn ornament_extent(size: Option<u32>, img_w: u32, img_h: u32, text_w: f64, text_h: f64, fallback: (f64, f64)) -> (f64, f64)` in `export/mod.rs` — `None` returns the fallback box fitted as today (call the existing fit logic with `fallback` as max box); `Some(p)` returns `ornamentBox` semantics (width `text_w*p/100`, aspect kept, height ≤ `text_h/3`). Units are the caller's (EMU for docx, inches for ODT). Effective size = node `size` (valid 10–100) else `book.scene_break_size` else None.

- [ ] **Step 1: Write failing tests.** Unit: `ornament_extent` mirrors the TS `ornamentBox` cases (same numbers); None returns exactly the old fitted extent. docx: with no size set the drawing extent equals today's (pin the existing numbers for a known fixture picture); with node size 50 the `wp:extent` cx equals 50% of the text width in EMU; with book default 30 and node size absent → 30%; node 60 over default 30 → 60%; corrupt node size `"big"`/500/12.5 → falls to default, then none; a glyph/fleuron break with size set emits no drawing. odt: same cases on `svg:width`/`svg:height` in inches. epub: size set → the `<img class="ornament">` carries `style="width:N%;max-height:..."` (or a class + CSS rule — builder's choice, but test the resulting width percent), none set → markup unchanged from today.
- [ ] **Step 2:** Run `cargo test export` — expect FAIL on the new tests.
- [ ] **Step 3:** Implement `ornament_extent` once in `export/mod.rs`; each exporter calls it. Text width/height come from the values already in scope (`max_img_w`/`max_img_h` for docx; the equivalent for ODT; EPUB uses CSS percentages and `max-height: 33vh`-style cap or an `em` equivalent — builder's call, documented in a comment).
- [ ] **Step 4:** `cargo test` passes; also `pnpm test` and `pnpm check` (unchanged).
- [ ] **Step 5: Commit** — `feat(ornament): Word, ODT and EPUB exports honour the ornament size`.

---

### Task 3: Editor, Read page and print show the size; number fields

**Files:**
- Modify: `src/lib/editor/extensions/sceneBreak.ts` (node view applies size; command), `src/lib/components/Editor.svelte` (options bar fields; CSS), `src/lib/components/ReadView.svelte` (CSS/inline style for `.scene-break-img`), `src/lib/wiki/DocNode.svelte` if it renders scene breaks (check), and whatever the print/preview path uses for scene-break images (find with `grep -rn "scene-break" src`)
- Test: `src/lib/editor/images.test.ts` or a new `sceneBreakSize.test.ts` beside it; `src/lib/components` tests for the options bar if an Editor test exists (find); ReadView tests

**Interfaces:**
- Consumes: Task 1 (`effectiveSize`, `bookStyle.sceneBreak.size`, `bookStyle.setSceneBreakSize`, node attr `size`).
- Produces: command `setSceneBreakSize: (size: number | null) => ReturnType` (updates the selected node's `size`; null clears; invalid values are cleaned with `cleanSize`); editor node view sets `img.style.width = N%` and `img.style.maxHeight = 33%-of-text-height equivalent` (use `max-height: 33vh`-style CSS only if the editor column has no better reference; builder's call, documented) when `effectiveSize` is non-null, and leaves the existing CSS class behaviour alone when null; the node view's `render` also re-runs when the book default size changes (the existing `refresh()` storage hook).

- [ ] **Step 1: Write failing tests.** Node view: with own size 40 the rendered ornament `img` has width 40%; with no own size and default size 25 → 25%; own beats default; corrupt attr ignored; glyph break has no img. Command: `setSceneBreakSize(40)` sets the attr, `null` clears, `150`/`"x"` leaves it unset. Options bar (selected image-ornament break): a labelled number field "Size (% of text width)" shows the break's own size or the effective default as placeholder, changing it calls the command; a "Use default size" button clears it; next to "Choose default image…" a "Default size (%)" field and "Standard size" button call `bookStyle.setSceneBreakSize`; out-of-range typed values show an inline message and are not saved; fields appear only when the effective style is the image ornament. Read page: the ornament `img` gets the same width style (test through ReadView render with a fixture doc containing a scene break node with size).
- [ ] **Step 2:** Run the focused tests — expect FAIL.
- [ ] **Step 3:** Implement. Use the same helper for editor and Read so the size means one thing.
- [ ] **Step 4:** Focused tests pass; `pnpm test`, `pnpm check`.
- [ ] **Step 5: Commit** — `feat(ornament): show and edit the ornament size in the editor and Read page`.

---

### Task 4: Drag handle with keyboard control

**Files:**
- Create: `src/lib/ornamentResize.ts`, `src/lib/ornamentResize.test.ts`
- Modify: `src/lib/editor/extensions/sceneBreak.ts` (node view adds the handle while selected), `src/lib/components/Editor.svelte` (CSS and the live announcement)

**Interfaces:**
- Produces: `createOrnamentDrag(host: { size: () => number; textWidth: () => number; set: (size: number, commit: boolean) => void })` returning `{ down(ev: PointerEvent): void; move(ev: PointerEvent): void; up(ev: PointerEvent): void; cancel(): void }` — pointer drag with capture; the size changes by `(dx / textWidth()) * 100` percentage points (rounded, clamped 10–100); movement under 3 px is ignored; `set(.., false)` while dragging, `set(.., true)` once on release (only if it moved); cancel restores the starting size (`set(start, true)` only if it had moved). `ornamentKey(key: string, shift: boolean, size: number): number | null` — ArrowRight/ArrowUp +1, ArrowLeft/ArrowDown −1 (Shift ±10), Home → 10, End → 100, clamped; other keys null.
- The node view renders, while selected, a handle element (`role="slider"`, `tabindex=0`, `aria-label="Ornament size, percent of text width"`, `aria-valuemin=10`, `aria-valuemax=100`, `aria-valuenow` = effective size or the standard size's equivalent percent computed from the rendered width), wired to `createOrnamentDrag` and `ornamentKey`. Live preview during the drag changes the image width only; the document update (one transaction, one undo step) happens on commit.

- [ ] **Step 1: Write failing tests** for `createOrnamentDrag` (pointer moves of +60 px over a 600 px text width raise the size by 10 points; clamps at 10 and 100; a 2 px move never calls `set`; commit once on release; cancel restores) and `ornamentKey` (each key, with and without Shift, clamps). Node view test: selecting a scene break with an image ornament shows the handle with the right aria attributes; ArrowRight on it calls the command (size +1); two keys then undo restores in the expected number of steps (one undo per committed change); the handle is absent for glyph breaks and when not selected.
- [ ] **Step 2:** Run the focused tests — expect FAIL.
- [ ] **Step 3:** Implement. The handle is a small corner square (CSS only in `Editor.svelte`'s scoped globals), visible when the node is selected; live announcement "Ornament size N percent of text width" on commit, using the Editor's existing live region (find it; add one if none).
- [ ] **Step 4:** Focused tests pass; `pnpm test`, `pnpm check`.
- [ ] **Step 5: Commit** — `feat(ornament): drag handle and keyboard control for the ornament size`.

---

### Task 5: Docs

**Files:** `CHANGELOG.md`, `README.md` (the Writing/scene-break text if it describes ornament images)

- [ ] **Step 1:** Add a CHANGELOG paragraph under Unreleased: scene-break image ornaments can be resized (drag the corner handle, or the Size field; per break or as the book default; keyboard: the handle takes arrow keys, Shift for ten); the size is a percent of the text width with a height cap, applies in the editor, Read page, print, Word, ODT and EPUB; books without a size look as before; imported ornaments start at the standard size. State plainly: checked by automated tests only; the exports were not opened in Word/ODT readers/EPUB readers and the drag has not been tried in a real window.
- [ ] **Step 2:** Update the README sentence(s) about ornaments.
- [ ] **Step 3:** `pnpm test`, `pnpm check`; **Commit** — `docs: ornament size`.
