# Read: Book view and Reference view (paged) — design

Part 2 of 5 from the author's feedback round (1 import formatting: done; 2 Read page view; 3 chapter dashboard; 4 bookshelf home; 5 graph cleanup).

## Intent and why
The author finds the Read tab "not the reader's view": it should feel like reading the book physically, as it would look published, with pages. Today `/read` is a read-only editor in a 42rem column (`ReadView.svelte`) with name highlighting, a character filter and a side panel. The author wants two ways to read a chapter, both paged and both keeping the document's indentation:
- **Book view:** pages only, like the published book.
- **Reference view:** the same pages plus the character highlights (and today's filter and side panel).

## Goals
- A paged layout of the current chapter in the book's own trim size, margins, body font, size and line height (from the book style settings), with page breaks and a page indicator ("Page 3 of 12").
- Paragraph indents, spacing, line height and alignment honoured (part 1): the paragraph-format extension and the book default are applied in the Read editor.
- A Book view / Reference view switch; Reference keeps every current Read feature (highlight toggle, "Only" filter, legend, "Characters in this chapter" panel, clicking a name opens the entry).
- Page navigation by buttons and keyboard (arrow keys / PageUp / PageDown), usable without a mouse.

## Non-goals
- Exact print pagination. Breaks are an approximation, as the existing Print preview states; the print engine decides real breaks.
- Whole-book continuous reading across chapters (Read stays per chapter, with Previous/Next chapter as today).
- Two-page spreads, mirrored margins, page-number fidelity with print, chapter-opener ornaments, front/back matter pages.
- Editing in Read.

## Anti-goals
- Book view and Reference view looking different from each other (spacing, line breaks) — a failure even if both "work".
- Highlights losing contrast on the page in any app theme.
- Regressing today's Read behaviour (focus return from the panel to the clicked name, keyboard activation of names, mention filter).

## Constraints
- No new dependencies; works in the desktop app and the web (WASM) build.
- Highlights are ProseMirror decorations inside the editor DOM, so the paged layout must lay out that same DOM (no re-rendering the text elsewhere).
- Layout values (page size, margins, font size) come from numbers/whitelisted fonts only (existing `fontCss`, `mmToPx`).

## Approaches
A. **One paged reader, two modes (chosen).** The existing Read editor is laid out as pages with CSS columns (one column = text area, tiled page background), as the Print preview already does; Book view hides highlights and the panel, Reference shows them. B. Book view from the real print document in an iframe + separate Reference renderer: closer to print but two renderers that can differ, and scripts are blocked in the iframe. C. Own pagination engine: exact breaks, large and fragile. The author chose A.

## Design (calls marked "my call" are the builder's starting point, not agreed)
- **Layout:** a pure helper builds the page geometry from the book layout settings (via `getBookLayout`) and reuses the Print preview's geometry helpers (`mmToPx`, tiled page background, column sizing; factor shared code out of `printPreview.ts` rather than copying). Inner and outer margins are averaged for display, as in the Print preview. Pages lay out left to right; the view scrolls to a page (snap) and shows the page indicator.
- **Typography:** body font, size and line height from the book style; paragraph indent/spacing from the part-1 attrs and `bookStyle.paraDefaults` (reuse `paraDefaultsVars` and the `ParagraphFormat` extension in the Read editor), falling back to the book's indent/spaced paragraph style. My call: the first page starts with the chapter heading, set as a simple centred title using the app's chapter label.
- **Colours:** my call: pages use the active app theme's background and text colours (keeps the author's accessibility themes and the highlight contrast), with a neutral surround.
- **Modes:** a two-option control "Book view / Reference view" (radio group). My call: Book view is the default and the choice is remembered on this device. Book view hides the highlight controls, legend and side panel and turns the mention decorations off; Reference shows today's bar and side panel. Switching keeps the reader on the same chapter and, where possible, the same page.
- **Navigation:** Previous/Next page buttons, page indicator (live region), arrow keys / PageUp / PageDown when the pages area is focused; reaching the last page's end offers Next chapter. Zoom: my call: a fit-to-height default with zoom steps like the Print preview.
- **Reference specifics:** names stay focusable, activate with Enter/Space/click, panel focus returns to the clicked name; the page must not split a mention's click target oddly (a name that wraps across a column break still works).

## Left to the builder
Column/page-fit mechanics (how a column break splits an image or a letter/thread block), snapping behaviour, zoom steps, how the page index is computed after fonts load or resize, mode persistence key, exact chapter-heading styling, and tests.

## Open items for the author
None blocking. Quick things to confirm when you try it: default mode, the paper colours, and whether you want the chapter heading on the first page.
