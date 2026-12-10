# Import Keeps Original Paragraph Formatting Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** DOCX/ODT imports keep their paragraph indents, spacing, line height and alignment, and newly typed paragraphs match the imported format.

**Architecture:** The Rust parsers resolve effective paragraph formatting (docDefaults/default style, named-style chain, direct formatting) into a `ParaFormat` on each `Para`. `import/doc.rs` writes it as optional attrs on TipTap `paragraph`/`heading` nodes, and records the most common body format as the book's paragraph default in `StyleSettings`. A TipTap extension renders the attrs and makes Enter copy them; exporters read them.

**Tech Stack:** Rust (`src-tauri`, quick_xml, serde_json, rusqlite; also built to WASM), Svelte 5 + TipTap 3, vitest.

**Spec:** `docs/superpowers/specs/2026-12-09-import-formatting-design.md`

## Global Constraints

- Shared Rust core must compile for Tauri and WASM; web build size budget is 1.8 MB gzip (`pnpm check:wasm-size`). No new heavy crates.
- New attrs are optional; books and tests that have none must behave exactly as today. No DB migration of stored chapter content.
- Units in attrs: points (`f64`, rounded to 0.5), except `lineHeight` (unitless multiplier, rounded to 0.05) and `align` (`"left"|"center"|"right"|"justify"`).
- Attr names (exact): `indentFirst`, `indentLeft`, `indentRight`, `spaceBefore`, `spaceAfter`, `lineHeight`, `align`. `indentFirst` may be negative (hanging indent).
- A value equal to the book default is stored as unset (attr omitted).
- Scope: paragraph and heading nodes only. No fonts, colours, tables, page setup.
- Existing import/export tests and fixtures must keep passing.
- Tests: `cd src-tauri && cargo test <filter>`; `pnpm test`; `pnpm check`.

## Review Focus

- Hanging indent (negative first-line) in a DOCX: kept negative, not clamped to 0, renders in editor.
- Garbage or extreme values (`w:ind w:left="99999999"`, non-numeric, negative spacing): clamped to 0..=720pt (indent first: -360..=720), never panics.
- Document where every paragraph has different spacing: no book default is chosen (no mode with >= 50% share), nothing is stripped.
- Old chapters with no attrs: render with book default / app look; Enter in them does not add attrs.
- List item paragraphs and scene breaks: do not receive body indent attrs, and blank-paragraph scene-break detection (`blank_breaks`) still fires.
- ODT with spacing only in `styles.xml` named styles (not automatic): still resolved.

---

### Task 1: `ParaFormat` type and DOCX resolution

**Files:**
- Modify: `src-tauri/src/import/mod.rs` (add type, field on `Para`)
- Modify: `src-tauri/src/import/docx.rs` (styles parse ~128-210, `run_part` ~438-790, tests at bottom)

**Interfaces:**
- Produces, in `import/mod.rs`:
  ```rust
  #[derive(Debug, Clone, Default, PartialEq)]
  pub struct ParaFormat {
      pub indent_first: Option<f64>, pub indent_left: Option<f64>, pub indent_right: Option<f64>,
      pub space_before: Option<f64>, pub space_after: Option<f64>,
      pub line_height: Option<f64>, pub align: Option<String>,
  }
  impl ParaFormat {
      pub fn merged_over(&self, base: &ParaFormat) -> ParaFormat; // self's Some wins
      pub fn normalised(self) -> ParaFormat; // round + clamp per Global Constraints
  }
  ```
  and `Para.fmt: ParaFormat` (default empty; set in `Para::new`).

- [ ] **Step 1: Write failing tests** in `docx.rs` tests, using existing `build_docx_parts`/`build_docx`:
  - `reads_direct_indent_and_spacing`: `<w:ind w:firstLine="720" w:left="360"/><w:spacing w:before="120" w:after="240" w:line="360" w:lineRule="auto"/>` → `indent_first == Some(36.0)`, `indent_left == Some(18.0)`, `space_before == Some(6.0)`, `space_after == Some(12.0)`, `line_height == Some(1.5)`.
  - `style_chain_and_doc_defaults_resolve`: style `Body` sets firstLine 720, a style based on it overrides spacing after, docDefaults `w:pPrDefault` sets line 276; paragraph with the derived style gets all three.
  - `direct_formatting_overrides_style`; `hanging_indent_is_negative_first` (`w:hanging="360"` → `-18.0`); `jc_values_map` (`both`→`justify`, `right`, `center`, `left`/`start`); `extreme_values_are_clamped` (`w:left="99999999"` → `720.0`, `w:after="abc"` → `None`).
- [ ] **Step 2: Run** `cd src-tauri && cargo test import::docx` — expect the new tests FAIL (field missing).
- [ ] **Step 3: Implement.** Add `ParaFormat`, `merged_over`, `normalised` in `mod.rs`. In `docx.rs` extend the style record (`StyleInfo`) with `fmt: ParaFormat` read from `w:ind` (`firstLine`, `hanging`, `left`/`start`, `right`/`end`, twips ÷ 20), `w:spacing` (`before`, `after` twips ÷ 20; `line` ÷ 240 when `lineRule` is `auto`/absent, otherwise ignore), `w:jc`, within `in_ppr`, for both style definitions and `w:pPrDefault`. `resolve()` merges root-most first (docDefaults → based-on chain → style). `run_part` collects direct `w:pPr` values the same way and sets `para.fmt = direct.merged_over(&resolved).normalised()` where `centered` is set today (~line 741). Keep `centered` as is.
- [ ] **Step 4: Run** `cargo test import::` — all pass.
- [ ] **Step 5: Commit** `git add src-tauri/src/import/mod.rs src-tauri/src/import/docx.rs && git commit -m "feat(import): resolve DOCX paragraph indent, spacing, line height, alignment"`

### Task 2: ODT resolution

**Files:**
- Modify: `src-tauri/src/import/odt.rs` (`read_styles` ~95-170, para build ~315, tests)

**Interfaces:**
- Consumes: `ParaFormat` from Task 1.
- Produces: `Para.fmt` filled for ODT, same units and normalisation.

- [ ] **Step 1: Failing tests** in `odt.rs` (use `build_odt`): `reads_text_indent_margins_and_line_height` (`fo:text-indent="0.5in"` → 36.0, `fo:margin-left="0.25in"` → 18.0, `fo:margin-top="6pt"`, `fo:margin-bottom="0.1667in"` → 12.0, `fo:line-height="150%"` → 1.5, `fo:text-align="justify"` → `"justify"`); `named_style_in_styles_xml_resolves` (spacing only in `styles.xml`, paragraph uses it via `style:name`); `parent_style_inherited` (`style:parent-style-name`); `lengths_in_cm_mm_pt_in_all_convert`.
- [ ] **Step 2: Run** `cargo test import::odt` — FAIL.
- [ ] **Step 3: Implement** a `length_to_pt(&str) -> Option<f64>` helper (pt, in, cm, mm, px at 96dpi; percent only for `line-height`); read the attrs listed above in the `paragraph-properties` branch into the style record; resolve through parent chain like `resolve_para` does for `centered`; set `para.fmt` where `para.centered = pres.centered` (~315). `text-align="start"/"end"` map to `left`/`right`.
- [ ] **Step 4: Run** `cargo test import::` — pass.
- [ ] **Step 5: Commit** `feat(import): resolve ODT paragraph formatting`

### Task 3: Write attrs onto nodes and choose the book default

**Files:**
- Modify: `src-tauri/src/import/doc.rs` (`build`, `Built`), `src-tauri/src/import/commit.rs`, `src-tauri/src/import/store.rs` only if needed to carry the default
- Test: `src-tauri/src/import/doc.rs` tests (or `fixtures.rs` if that is where doc tests live)

**Interfaces:**
- Consumes: `Para.fmt`.
- Produces:
  ```rust
  pub fn body_default(paras: &[Para]) -> ParaFormat; // in doc.rs
  ```
  `BuildCtx` gains `pub default: &'a ParaFormat`; `Built` unchanged. `ProposedChapter`/import result gains `para_default: Option<ParaFormat>` serialised as JSON object with the camelCase attr names, so the commit step can store it (Task 4).

- [ ] **Step 1: Failing tests:**
  - `body_default_is_the_mode_of_normal_paragraphs`: 10 normal paras (7 with firstLine 36pt/after 0, 3 other) → default has indent_first 36, space_after 0.
  - `no_default_when_no_majority`: 4 paras all different → `body_default` is empty.
  - `attrs_written_only_when_different_from_default`: para equal to default has no attrs; a differing para has e.g. `{"indentFirst":0}` on `paragraph`.
  - `headings_get_attrs_lists_and_scene_breaks_do_not`.
  - `blank_breaks_still_detected_with_spacing` (existing blank-paragraph scene-break test shape, with fmt set).
- [ ] **Step 2: Run** `cargo test import::doc` — FAIL.
- [ ] **Step 3: Implement** `body_default`: mode per field across `ParaKind::Normal`, non-break paragraphs with non-empty text, a value counts only if it holds ≥ 50% of those paragraphs; fields without a majority stay `None`. In `build`, a helper `attrs_for(p, ctx) -> Option<Value>` emits only fields differing from `ctx.default`; attach to `paragraph`/`heading` nodes (not list-item paragraphs, not scene breaks). Compute the default once per import across all chapters' paragraphs and thread it via `BuildCtx`; return it in the import result.
- [ ] **Step 4: Run** `cargo test import::` — pass.
- [ ] **Step 5: Commit** `feat(import): store paragraph formatting as node attrs and pick the book default`

### Task 4: Persist the book paragraph default

**Files:**
- Modify: `src-tauri/src/commands/book_styles.rs` (`Body` struct ~88, validation ~240, tests), `src-tauri/src/import/commit.rs`, `src/lib/types.ts`
- Test: `book_styles.rs` tests, `commit.rs` tests

**Interfaces:**
- Consumes: import result `para_default` (Task 3).
- Produces: `StyleSettings.body.para_defaults: Option<ParaDefaults>` (serde `default`, `skip_serializing_if` none; camelCase fields matching Global Constraints). TS: `export type ParaFormat = { indentFirst?: number; indentLeft?: number; indentRight?: number; spaceBefore?: number; spaceAfter?: number; lineHeight?: number; align?: 'left'|'center'|'right'|'justify' }` and `BookStyle.body.paraDefaults?: ParaFormat`.

- [ ] **Step 1: Failing tests:** old stored JSON without the field still loads; out-of-range value (`spaceAfter: 5000`) is rejected by validation with a message containing "Paragraph"; committing an import with a non-empty default writes it to the book's style settings and does not overwrite an existing book default unless the book had no chapters yet (test both).
- [ ] **Step 2: Run** `cargo test book_styles import::commit` — FAIL.
- [ ] **Step 3: Implement** field, validation (same clamps as Global Constraints), and commit-time write. Keep `paragraph_style` ("indent"/"spaced") as the fallback when `para_defaults` is absent.
- [ ] **Step 4: Run** `cargo test` — all pass; `pnpm check` clean.
- [ ] **Step 5: Commit** `feat(styles): per-book paragraph defaults, set from imports`

### Task 5: Editor attrs, rendering, inheritance on Enter

**Files:**
- Create: `src/lib/editor/extensions/paragraphFormat.ts`, `src/lib/editor/paragraphFormat.test.ts`
- Modify: `src/lib/components/Editor.svelte` (extensions list ~80), `src/lib/stores/bookStyle.svelte.ts` (expose `paraDefaults`)

**Interfaces:**
- Produces: `ParagraphFormat` extension adding global attrs to `paragraph` and `heading`; command `setParagraphFormat(fmt: ParaFormat): ReturnType`; `formatToStyle(fmt: ParaFormat): string` (CSS string, pure, exported for exporters' tests).

- [ ] **Step 1: Failing tests** (follow `editor.test.ts` setup): `renders_attrs_as_css` (`indentFirst: 36` → `text-indent: 36pt`; `align: 'justify'` → `text-align: justify`; `lineHeight: 1.5`; `spaceBefore/After` → `margin-top/bottom` in pt; `indentLeft/Right` → `margin-left/right`); `parses_html_back` (round trip via `getHTML`/content); `enter_copies_format_to_the_new_paragraph`; `unset_attrs_render_no_style`; `old_doc_without_attrs_unchanged`; `setParagraphFormat_applies_to_selected_blocks`.
- [ ] **Step 2: Run** `pnpm vitest run src/lib/editor/paragraphFormat.test.ts` — FAIL.
- [ ] **Step 3: Implement** the extension with `addGlobalAttributes` (types `['paragraph','heading']`, `default: null`, `keepOnSplit: true` so Enter inherits) and `renderHTML` via `formatToStyle`. Register it in `Editor.svelte`. Unset attrs fall back to CSS variables from `bookStyle.paraDefaults` set on the editor element, so new paragraphs in an imported book match.
- [ ] **Step 4: Run** `pnpm test && pnpm check` — pass.
- [ ] **Step 5: Commit** `feat(editor): paragraph indent/spacing/alignment attrs that new paragraphs inherit`

### Task 6: Paragraph format control

**Files:**
- Create: `src/lib/components/ParagraphFormat.svelte`, `src/lib/components/ParagraphFormat.test.ts`
- Modify: `src/lib/components/Editor.svelte` (toolbar)

**Interfaces:**
- Consumes: `setParagraphFormat` (Task 5).

- [ ] **Step 1: Failing tests:** control shows the current paragraph's effective values (attr, else book default); changing "First-line indent" calls the command with `{ indentFirst: n }`; "Reset to book default" clears the attrs; every input has an accessible label; keyboard operable.
- [ ] **Step 2: Run** `pnpm vitest run src/lib/components/ParagraphFormat.test.ts` — FAIL.
- [ ] **Step 3: Implement** a compact popover with number fields (indent first/left/right, space before/after in pt, line height) and an alignment select, in the toolbar style of existing `Editor.svelte` buttons.
- [ ] **Step 4: Run** `pnpm test && pnpm check` — pass.
- [ ] **Step 5: Commit** `feat(editor): paragraph format control`

### Task 7: Exporters honour the attrs

**Files:**
- Modify: `src-tauri/src/export/docx.rs` (`PPr`, `text_para` ~230, heading ~248), `src-tauri/src/export/odt.rs`, `src-tauri/src/export/print.rs`, `src-tauri/src/export/epub.rs`; tests in `export/odt/tests.rs`, `export/print/tests.rs`, `export/epub/tests.rs`, and docx tests

**Interfaces:**
- Consumes: node attrs (Global Constraints names).
- Produces: `fn fmt_from_node(n: &Value) -> ParaFormat` in `export/style.rs`, shared by all four exporters.

- [ ] **Step 1: Failing tests**, one per exporter: a paragraph with `{"indentFirst":36,"spaceAfter":12,"lineHeight":1.5,"align":"justify"}` yields `w:ind w:firstLine="720"` + `w:spacing w:after="240" w:line="360" w:lineRule="auto"` + `w:jc w:val="both"` (DOCX); equivalent `fo:` attrs on an automatic style (ODT); equivalent inline CSS (print, EPUB). Paragraph without attrs produces byte-identical output to today. Explicit paragraph attrs win over book-style paragraph settings.
- [ ] **Step 2: Run** `cargo test export::` — FAIL.
- [ ] **Step 3: Implement** `fmt_from_node` plus per-exporter emission (DOCX: extend `PPr`; ODT: generated automatic paragraph style per distinct format, deduplicated; HTML: inline `style`). Round-trip test: import the DOCX fixture, export DOCX, re-import, `fmt` equal.
- [ ] **Step 4: Run** `cargo test && pnpm test && pnpm check:wasm-size` — pass, within budget.
- [ ] **Step 5: Commit** `feat(export): write paragraph formatting to DOCX, ODT, print and EPUB`

### Task 8: End-to-end check and docs

**Files:**
- Modify: `CHANGELOG.md`, `README.md` (import section)
- Test: `src/routes/import/import.page.test.ts`

- [ ] **Step 1: Failing test:** importing a fixture with first-line indent and paragraph spacing, then opening a chapter, shows paragraphs with that `text-indent`/margin, and a new paragraph (Enter) carries them.
- [ ] **Step 2: Run** `pnpm vitest run src/routes/import` — FAIL.
- [ ] **Step 3: Wire any missing plumbing** found by the test (import review preview should show the formatting); add a CHANGELOG entry and one README line saying imports keep paragraph indents and spacing.
- [ ] **Step 4: Run** full `cargo test && pnpm test && pnpm check` — pass; manually import a real DOCX and ODT with `pnpm tauri dev` and confirm they look like the source.
- [ ] **Step 5: Commit** `docs: note import formatting; add end-to-end import test`
