# WorldForge (working name)

A desktop app for authors that combines a manuscript editor with a linked world-building database. Your characters, places, and lore live next to the chapters that mention them, and the app keeps the two connected: aliases are understood, mentions are indexed, and search finds a character by any of their names.

It is a local-first replacement for Alhora. Nothing leaves your machine.

The product spec is in [IDEA.md](IDEA.md). Original notes are in [Original.md](Original.md).

## Status

V1 is built (all 17 steps of the IDEA.md build order). It has automated test coverage, but it has not yet had a full manual pass in the real app. See [Known gaps](#known-gaps).

## Features

- **Multi-book worlds**: one world can hold several books. The Home page lists them as cards (title, chapters, words, last edited) with create, rename, move up/down and delete (with a confirmation that says what is lost). A book switcher in the header sets the active book, which Write, Read, Import, Export and Progress work on. Entries, wiki, maps, graph, family, timeline and boards stay world-wide, and "appears in" lists chapters grouped by book. Import lets you choose the target book; export covers the active book only.
- **Writing**: chapter editor with outline, word counts, autosave, revision history, and block moving (drag handle or Alt+↑/↓), and custom blocks: letters (Ctrl/Cmd+Alt+L) and text threads (Ctrl/Cmd+Alt+T; Enter adds a message, Ctrl/Cmd+Alt+S switches side, Ctrl/Cmd+Alt+Backspace removes one). They export to DOCX as styled, indented paragraphs. Tab indents; Esc then Tab leaves the editor.
- **Spell-check and autocorrect**: bundled Hunspell-compatible dictionary. Names and glossary terms are never "corrected".
- **Import and export**: DOCX and ODT import with chapter detection and a review screen. DOCX export, and reflowable EPUB 3 export (Export page, Format: EPUB) built from the book style, with an in-app e-reader preview (phone-shaped frame, text size, light/sepia/dark, previous/next page).
- **Print / PDF**: Export page, Format: Print / PDF. A page preview (sandboxed iframe, page-sized sheets at the trim proportions, zoom buttons or a select, keyboard scrolling) and a "Print / Save as PDF…" button that opens a separate print window with only the book and then the system print dialog, where you choose "Save as PDF" or a printer. Uses the book style: trim size, mirrored inner/outer margins, font, chapter headings and new-page rule, scene-break symbol, front and back matter in order, an optional table of contents (titles with links, no page numbers) and optional running page numbers. The app does not write the PDF itself.
- **World entries**: aliases, templates (including a System / Rule template with structured Costs, Limits and Exceptions lists), tags, chapter breakdowns, relationships, memberships, and a mention index with highlights in the reading view.
- **Timeline and calendars**: in-world events in story-time order (separate from chapter order) on the Timeline page, with custom calendars (ordered months, optional weekday names and eras), imprecise dates (a year alone is fine), participants, optional links to an event entry and a chapter, and a filter by entry. Characters can carry structured birth and death dates (beside the free-text fields) that give ages as of any event.
- **Boards**: free-form canvas boards (Boards page) with sticky notes, entry cards (name, type and summary, linking to the entry) and images, plus connectors with optional labels. Pan and zoom, drag to move, and a full keyboard path: Tab moves between items, arrow keys move the selected one (Shift for larger steps), Delete removes it; position, size, colour, text and "Connect to…" are form fields, and a list of items and connections is an alternative to the canvas. Entry pages list the boards they appear on.
- **Per-book entry state and series bible**: each entry has a "Per book" section listing every book in story order with a role ("protagonist", "cameo"), a status ("alive", "missing") and a summary of how the entry stands in that book, added, edited and cleared with forms. Books where the entry is mentioned but has no state show a hint and an Add button. The Bible page is a world-wide table (entries by books) with role, status and mention counts per book plus first appearance, sortable by name or first appearance, filterable by type and by an alias-aware text search, with a compact print layout. State text is searchable, and the audit notes a state in a written book where the entry is never mentioned.
- **Book style**: per-book settings on the Export > Book style page: trim size (pocket, digest, trade, royal, A5, Letter, A4 or custom mm), margins (inner, outer, top, bottom), body font, size and line height, indented or spaced paragraphs, scene-break symbol, chapter heading format (number, words, roman or none; title shown or not; new page; space above), and optional title page, copyright, dedication, epigraph (front) and acknowledgements, about the author (back), in a fixed order. Per-field messages, reset to defaults, and a live sample-page preview. The Word export uses it when you pick the "Book style" layout.
- **Views**: relationship graph, family tree, maps (pins, regions, paths), place hierarchy and place pages.
- **Wiki**: in-app wiki with `[[links]]`, backlinks, broken-link report, and alias-aware search.
- **Tools**: world audit, glossary, progress page, themes (JSON files), backup and restore.

## Requirements

- [Node.js](https://nodejs.org/) 20+ and [pnpm](https://pnpm.io/)
- [Rust](https://rustup.rs/) (stable)
- Tauri 2 system prerequisites for your OS: <https://tauri.app/start/prerequisites/>

## Getting started

```sh
pnpm install
pnpm tauri dev      # run the desktop app with hot reload
```

The database is created on first launch as `worldforge.db` in the app data directory. A daily automatic backup is made while the app runs.

## Common commands

| Command | What it does |
| --- | --- |
| `pnpm tauri dev` | Run the desktop app in development |
| `pnpm tauri build` | Build a release bundle |
| `pnpm test` | Frontend tests (vitest) |
| `pnpm check` | Svelte and TypeScript type checks |
| `cargo test --manifest-path src-tauri/Cargo.toml` | Rust tests |
| `pnpm dev` | Frontend only in a browser (no backend; most screens will not work) |

## Architecture

- **Shell**: Tauri 2. **Frontend**: SvelteKit static SPA (`ssr = false`), Svelte 5, TipTap 3. **Storage**: SQLite (bundled rusqlite) with FTS5.
- **One data door**: the UI only reaches data through `src/lib/data/adapter.ts`, implemented in `src/lib/data/tauri.ts`. Every `invoke()` call lives there.
- **Rust owns the data**: DB access, migrations, import/export, backup, spell-check, and the mention scanner live in `src-tauri/src/`. Commands are thin wrappers (`commands/mod.rs`) over pure functions that take a `&Connection`, so they are tested against in-memory databases.
- **Derived data is rebuilt, not hand-maintained**: plain text, word counts, mentions, wiki links, and search indexes are regenerated from the source content.
- **Migrations**: ordered list in `src-tauri/src/db/mod.rs`, tracked with `PRAGMA user_version`. Add a new SQL file and append it; never edit an applied one.
- **Mention scanner parity**: the scanner exists in Rust and TypeScript (`src/lib/mentions.ts`). Shared JSON fixtures (`mentions-parity.json`, `wikilinks-parity.json`) keep the two in step; change both together.
- **Pure wiki components**: `src/lib/wiki/` components take props and callbacks only. A test forbids importing stores, data, or Tauri there.
- **Calendars and dates**: the pure `calendar` module (validate, compare, format, age) is Rust-only; the UI gets formatted labels and ages from commands. Eras have stable ids and share one year line; the default calendar is created lazily per world. Structured life dates are stored in an entry's `fields` under `_born` and `_died`.
- **Boards**: `boards`, `board_items` and `board_links` (migration 0004). Coordinates are board units (pixels at zoom 1). Deleting an entry or an image removes the cards or image items that show it, and their connectors (cascade, no placeholders); notes are never affected. Colours are a fixed list of names. Position changes and edits are applied locally at once and sent to the adapter after a short pause (`moveBoardItems` batches a drag or a run of arrow-key nudges), and are flushed when the board is left. Updating an entry keeps its `_`-prefixed fields (life dates) when an incoming `fields` object lacks them.
- **Books and the active book**: `commands/books.rs` holds list/create/update/reorder/delete and the active-book setting (`settings.active_book_id`, falling back to the first book in story order, so older single-book databases need no migration). `get_book` returns the active book. The one story-order clause is `STORY_ORDER` in that file; every cross-book query uses it. `manuscript.open(id)` switches the active book when it is given a chapter from another book, so the outline and the editor never disagree. Deleting a book cascades its chapters, revisions, mentions, imports and search rows; relationship, membership, family, partnership, reveal and timeline links to its chapters are set to NULL and the rows are kept (a NULL start means "from the start", a NULL end means "ongoing").
- **Per-book states**: `entry_book_states` (migration 0005), one row per (entry, book), cascading with either. `commands/book_states.rs` holds the validated CRUD (limits: role 60, status 60, summary 5000 characters; entry and book must share a world) and `series_bible`, which assembles the Bible table from the mention index and the states. State text is appended to `entries.body_text` (via `entries::reindex_entry`) so it is full-text searchable. Not shown on the published wiki page (the notes are author-facing and may hold spoilers).
- **Book style settings**: `book_style_settings` (migration 0006), one JSON row per book, validated and normalised by `commands/book_styles.rs` (whitelisted fonts and trim presets, numeric ranges, text limits; commands `get/update/reset_book_layout_cmd`). No row is required: defaults apply, and an unreadable row falls back to them. This is separate from the older loose `book_styles` config (scene-break choice, words per page). `export/style.rs` resolves the settings into neutral values (mm, pt, a CSS font stack, ordered matter pages, the chapter-heading rule) for every exporter; the DOCX exporter reads them when `layout` is `"book"` (the `manuscript` and `clean` presets are unchanged), the EPUB exporter reads them always (defaults when none are saved), and print will read the same struct. The scene-break symbol only replaces the `* * *` default; fleuron and image breaks keep their own look. `src/lib/bookLayout.ts` mirrors the Rust ranges for early messages; Rust stays authoritative.
- **EPUB export**: `export/epub.rs` is a pure builder (book, chapters, an image source, an identifier and a timestamp in; bytes out) that first assembles a `Package` (XHTML page fragments, a stylesheet, image files) and then zips it: `mimetype` first and stored, `META-INF/container.xml`, `OEBPS/content.opf` (metadata, manifest, spine), `nav.xhtml` plus `toc.ncx`, `styles/style.css`, one XHTML file per chapter and per front/back matter page. Chapter content goes through its own TipTap-to-XHTML mapping (same node coverage as the DOCX exporter; letters and text threads become `div.letter` / `div.thread p.msg-left|right`; empty paragraphs are dropped). All text is escaped by the DOCX `xml_escape`; the stylesheet embeds only the whitelisted font stack and em values. The `book_id` gives a stable `urn:uuid:` identifier. Commands: `export_epub_cmd` (same `check_dest_ext`, alt-text gate and atomic write as DOCX) and `epub_preview_cmd`, which returns the same pages (images inlined as data URLs) and CSS. `EReaderPreview.svelte` (props only) shows one page at a time in an iframe with `sandbox=""` (no scripts, no same-origin) and a CSP meta tag; `src/lib/ereader.ts` builds the document.
- **Print PDF export**: `export/print.rs` builds one standalone HTML document from the same `epub::assemble` package as the EPUB (so chapter markup, escaping and `data:` image inlining are shared, not copied; `Package::inline_images` is the shared helper). Its stylesheet is the EPUB stylesheet plus print rules: `@page { size; margin }`, `@page :left` / `:right` with inner and outer margins swapped (page 1 is a right-hand page), `break-before: page; break-before: right` for chapters (when the style says "new page"), title page, dedication, epigraph and contents, `break-before: page` for copyright and back matter, `orphans`/`widows`, and page numbers as `@bottom-left` / `@bottom-right` margin boxes (the title page is on a named page without a number). Each EPUB page becomes a wrapper `div.pb.pb-<kind>` with an id, which the contents list links to. The document carries a CSP (no scripts, only `data:` images). Commands: `print_document_cmd` (HTML plus page geometry; the alt-text gate is not applied, since paper has no alt text), `open_print_window_cmd` (creates the `print` window on the `/print` route and hands it the request as a JSON initialization script) and `print_window_cmd` (macOS: `WebviewWindow::print()`, other platforms: `window.print()`). The `/print` route skips the app layout, replaces its own document with the print document (`document.write`, so no app styles apply), adds a toolbar that is hidden in print, and opens the dialog once. `PrintPreview.svelte` (props only) and `src/lib/printPreview.ts` build the on-screen preview: the print document plus a screen-only style that lays the text out as page-sized CSS columns on a tiled sheet background. It is an approximation: left and right margins are averaged and right-hand chapter starts are not shown. The capability file lists the `print` window.
- **Story order** is (book series order, chapter position). "As of chapter N" queries use inclusive bounds where NULL means open.

## Conventions

- Every mouse action has a keyboard or form alternative. Graph, family tree, and atlas have list or table alternatives.
- File paths from the UI are untrusted: the asset store is confined to `assets/<name>`, and restore validates the zip, schema version, and integrity before replacing anything (and takes a pre-restore backup first).
- Theme values are whitelisted so a theme file cannot inject CSS. FTS user input is quoted.

## Project layout

```
src/routes/        pages: home, bible, write, read, import, world, wiki, graph, atlas, family,
                   timeline, boards, glossary, progress, audit, export (and export/style), backup
src/lib/data/      adapter + Tauri implementation
src/lib/editor/    TipTap extensions
src/lib/wiki/      pure wiki components
src/lib/templates/ built-in entry templates (JSON)
src/lib/themes/    theme loading and validation
src-tauri/src/     Rust: db, commands, calendar, mentions, import, export, spell, audit, backup
```

## Known gaps

- Not yet clicked through in the real app: entry editing, audit page, family and relationship forms, native file dialogs, mouse dragging of blocks and map items, restore with window reload, PNG export.
- DOCX export is verified in LibreOffice only, not Microsoft Word or Google Docs.
- Import does not bring over footnotes, images, or comments. Tables become plain paragraphs. Chapter detection rules are untuned on real manuscripts.
- Re-importing an exported DOCX loses some formatting (numbered lists become bullets, scene-break styles reset).
- Maps are the minimal useful version.
- Multi-book: opening the app still lands on Write (the active book), not Home. Books have no cover images. A new book starts with one empty "Untitled" chapter. Deleting a book clears the chapter bounds of relationships, memberships and similar links that pointed into it (they become open-ended); it does not try to re-point them. Multi-book screens have automated tests only, not a manual pass in the real app.
- Boards: items cannot be resized by dragging (use the size fields), there is no multi-select, undo, snapping or free-hand drawing, and connectors are straight lines without arrowheads. A long press-and-drag on touch screens is untested. Boards have automated tests only (Rust, vitest with jsdom), not a manual pass in the real app, and are not part of the published wiki.
- Calendars have no leap years, year-zero rules or weekday calculation (weekday names are display only). Months are referenced by position, so reordering months changes what stored dates mean. Birth and death use the calendar they were entered in; ages across two calendars are not computed. The timeline is a list (no visual time axis) and is not part of the published wiki. The timeline and calendar screens have automated tests only, not a manual pass.
- Book style: the Word export honours it, and so does EPUB (reflowable: font, line height, paragraph style, scene-break symbol, chapter headings, title page, matter; trim size and margins are ignored), and print PDF reads it too (see the next item), so the sample-page preview is an approximation. Page size, margins, fonts and front/back matter are only applied with the "Book style" layout. The book's inch-based trim size in Book details (used for page estimates) is separate from the style's trim size. Fonts are named, not embedded. Front and back matter pages are plain text (no drop caps, running heads or images); re-importing such a DOCX folds the back matter into the last chapter. Verified by automated tests (including XML well-formedness of the written parts) only, not opened in Word or LibreOffice or clicked through in the app.
- EPUB: automated tests only (structure, escaping, style, zip and XML round trip with the `zip` and `quick-xml` crates). It has not been run through epubcheck (not installed in the development environment) and has not been opened in a real e-reader (Apple Books, Kobo, Kindle via conversion, Calibre). No cover image, no embedded fonts (fonts are named with fallbacks), no drop caps, no page-list or semantic part/series metadata, and WebP images may not show on older readers. Blank paragraphs are dropped and chapter-new-page is implicit (one file per chapter). The e-reader preview is a scrolled web view with the exporter's CSS, not a real reading system: no pagination, and rendering differs from real devices. Author notes are never exported to EPUB. The EPUB always uses the book style, even if it was never saved (defaults apply).
- Print / PDF: the app only builds a paged-media HTML document and asks the webview to print it. There is no layout engine, so the app cannot count pages, fill page numbers into the contents, keep chapter openers or widows exactly, or embed fonts (fonts are named with fallbacks; the print engine substitutes). What was checked: with Chromium (Playwright, `page.pdf` with `preferCSSPageSize`) a generated 127 x 203.2 mm sample gave a 360 x 576 pt page size, mirrored margins (left pages: outer margin on the left; right pages: inner margin on the left, measured with `pdftotext -bbox`), page numbers from `@page` margin boxes (none on the title page), and a table of contents with working links. Also in Chromium, `break-before: right` was ignored (the document fell back to `page`, so chapters can start on a left-hand page; blank pages are not inserted). **Not exercised: WKWebView (macOS app), WebView2 (Windows) and WebKitGTK (Linux), and the Tauri print window itself.** Known or likely differences there: WebKit has not supported `@page` margin boxes (page numbers will probably be missing), the macOS print operation may take the paper size from the print dialog instead of CSS `@page size` (choose or create a matching paper size, or "Save as PDF" with a custom size), WebKit may not honour `break-before: right` or `:left`/`:right` margins, and `window.print()` behaviour differs by platform. There is no blank-page insertion and no fallback for page numbers beyond "none". The page preview is an approximation (averaged margins, no right-hand starts). Print has no automated test beyond the pure Rust and vitest tests and the Chromium check above, and has not been run in the real app. PDF/X, bleed, crop marks, cover and spine are not covered.
- Per-book states and the Bible have automated tests only (Rust, vitest with jsdom), not a manual pass in the real app. The Bible has no CSV export or copy-as-text, and per-book states do not appear on wiki pages. Mention counts follow the scanner (unresolved ambiguous aliases are not counted).

## Licenses

MIT. Third-party notices, including the bundled spell-check dictionary, are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
