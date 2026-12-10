# Import keeps original paragraph formatting — design

Part 1 of 5 from the author's feedback round (order: import formatting, Read page view, chapter dashboard, bookshelf home, graph cleanup). The other four get their own designs.

## Intent and why
Authors import DOCX/ODT manuscripts. Today the importer drops paragraph indents and spacing, collapses blank spacing paragraphs, and the editor has no place to store them, so the book comes in looking like the app, not like the author's document. The author wants the imported document's indentation and paragraph spacing inherited, and wants newly typed paragraphs to match that format.

## Goals
- Read paragraph formatting from DOCX and ODT: first-line indent, left/right indent, space before/after, line height, alignment.
- Store it on paragraphs (and headings) in the editor document model.
- Editor renders it; new paragraphs (Enter) inherit the formatting of the paragraph they split from.
- Round-trip into DOCX/ODT export; the Read page view (part 2) and print layout honour it.
- Resolved through style inheritance (document defaults, named styles, direct formatting) so values are the effective ones, not just direct overrides.

## Non-goals
- Lossless DOCX round-tripping (still out of scope per IDEA.md); fonts, colours and page setup are not part of this.
- Tables, columns, headers/footers.
- A full paragraph-style editor UI beyond a small inspector for the current paragraph's values.

## Anti-goals
- Importing so literally that books become unreadable (e.g. every paragraph carrying noise like 0.0001pt differences). Values are normalised and a value matching the book default is stored as "unset".
- Losing today's scene-break detection from blank paragraphs; spacing preserved must not break `blank_breaks`.

## Constraints
- Rust core is shared by Tauri and the WASM web build; parsing changes must work in both (WEB.md size budget 1.8 MB gzip).
- Existing books must keep loading: new attributes are optional, no migration of stored content needed.
- Existing import/export tests and fixtures must keep passing; new fixtures cover indent and spacing.

## Approaches considered
1. **Per-paragraph attributes (chosen).** Optional attrs on paragraph/heading nodes: `indentFirst`, `indentLeft`, `indentRight`, `spaceBefore`, `spaceAfter`, `lineHeight`, `align`. Importer resolves effective values; editor, export and Read honour them. Most faithful, most work.
2. **Imported style presets.** Cluster into named styles. Simpler, loses one-off formatting.
3. **App look only.** Rejected: it is the current problem.

Author chose 1, and chose that new paragraphs match the imported format.

## Design
- **Model:** a TipTap extension adds the optional attrs above to `paragraph` and `heading`, in points/em-normalised units, rendered as inline CSS. Unset means "book default".
- **Book default:** on import, the most common effective values across body paragraphs become the book's paragraph defaults (stored with the book's style settings alongside `book_styles`). New paragraphs with no explicit attrs use that default, and Enter copies attrs from the split paragraph. This is how "new paragraphs match" is met.
- **Importer:** `import/docx.rs` already resolves named styles; extend resolution to `w:pPr` (`w:ind`, `w:spacing`, `w:jc`) through docDefaults, style chain and direct formatting. `import/odt.rs` does the same for `fo:margin-*`, `fo:text-indent`, `fo:line-height`, `fo:text-align` via automatic and named styles. `import/doc.rs` carries the values onto nodes.
- **Blank paragraphs:** keep collapsing empty spacing paragraphs (and scene-break detection), but when the document used blank paragraphs as spacing, the preserved space-before/after already represents the visual gap.
- **Export and print:** `export/docx.rs`, `export/odt.rs`, and print/epub honour the attrs; where the book style (`book_styles`) conflicts, explicit paragraph attrs win.
- **Editor UI:** small paragraph-format control (indent, spacing, line height) acting on the selection; Tab/Shift-Tab continue to indent as today.

## Left to the builder
Unit normalisation, rounding and thresholds; how the book default is stored; the exact inspector UI; EPUB handling of line height; test fixtures.

## Open items for the author
None blocking. Image resizing for page breaks is a separate later item that depends on this work.
