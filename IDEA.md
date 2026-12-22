# Book World Editor: Project Specification

*Working draft. Inspired by Alhora's feature set, scoped to what the client actually uses.*

**Working name: Author's Ally**

---

## 1. Overview

A desktop application for authors that combines a **manuscript editor** with a **world-building database**, tied together so that characters, factions, and places are linked to the text they appear in.

**Core idea:** the manuscript lives inside the app and is the source of truth. World entries (characters, factions, places) are linked to chapters through aliases and an automatically maintained mentions index.

**Stack:** Tauri 2 (Rust backend) + Svelte 5 / SvelteKit (static SPA) + SQLite.

### Goals
- Write and edit the whole manuscript in-app, with a chapter outline and word counts.
- Build characters and factions, connect them, and find them in the text (including by alias).
- Import DOCX/ODT into the manuscript with automatic chapter detection; export to DOCX.
- 2D map building tied to world entries.
- Generate wiki pages from the world (author-only in V1, publishable in V2).
- Offline-first: all data on the author's machine, with a manual local backup (a zip of the database and assets) in V1.

### Non-goals (for now)
- Re-creating Alhora's bookshop, author page, marketplace, proof-of-authorship, or live collaboration.
- AI writing features.
- Lossless DOCX round-tripping (import normalizes into the app's own model).
- Cloud backup or sync (deferred to V3 or V4).
- ODT export (deferred to V2 or V3).

---

## 2. Scope by Phase

| Phase | Contents |
|---|---|
| **V1** | Manuscript editor, outline and word counts, DOCX/ODT import with chapter detection ("Chapter N. Title", Introduction, Epilogue), DOCX export, characters/factions/entries, aliases and mentions index, relationships and graph, chapter breakdowns, reading view with highlights, 2D maps (image + pins/regions), in-app wiki (entry templates, `[[links]]` and backlinks, tags and search, family tree, place hierarchy, lite world audit), markdown-style editing, themes, movable blocks, autocorrect, glossary, images, scene breaks, progress view (position, percent, word and estimated-page counts), chapter revision history, local backup |
| **V1.5** | Custom blocks (letters, text threads), systems/rules, timeline and calendars, canvas boards |
| **V2** | Book-style configuration, e-reader (EPUB) and print (PDF) formatting with page preview, publishable wiki as static pages (spoiler-aware), story lens (who knows what), series bible, **multiple books per world**, ODT export (V2 or V3) |
| **V3+** | Chapter detection without "Chapter N" labels (title-only chapters), ODT export if not done in V2, cloud backup/sync (V3 or V4) |

The schema in section 7 is designed for V2 from the start: a **world** contains **books**, and world entries belong to the world, not to a single book. A world with `is_series = 0` is one standalone book's own world; see section 5.

---

## 3. Architecture

```
┌───────────────────────────── Tauri app ─────────────────────────────┐
│  Svelte 5 UI (SvelteKit, adapter-static, ssr = false)               │
│    routes: write / world / canon / atlas / wiki / import            │
│    TipTap editor · graph view · map view                            │
│            │                                                        │
│    lib/data/adapter.ts  ← single interface the UI talks to          │
│            │                                                        │
│    ┌───────┴────────┐                                               │
│    │ tauri.ts       │  invoke() → Rust commands                     │
│    │ web.ts (later) │  IndexedDB, for a possible web build          │
│    └────────────────┘                                               │
├─────────────────────────────────────────────────────────────────────┤
│  Rust backend: SQLite, migrations, import, export, mention scanner  │
└─────────────────────────────────────────────────────────────────────┘
```

**Principles**
1. **The UI never calls `invoke()` directly.** All data access goes through the adapter interface.
2. **Rust owns the database,** migrations, import/export, and the mention scanner. Svelte holds view state only.
3. **Derived data is rebuilt, never hand-maintained** (word counts, mentions, plain text).
4. **Wiki components are pure** (props in, no app stores), so the same components render in-app now and in a static export later.

### Project structure

```
inkally/
├─ src-tauri/
│  ├─ src/
│  │  ├─ main.rs
│  │  ├─ db/
│  │  │  ├─ mod.rs
│  │  │  └─ migrations/           # 0001_init.sql, ...
│  │  ├─ commands/
│  │  │  ├─ entries.rs
│  │  │  ├─ chapters.rs
│  │  │  ├─ canon.rs
│  │  │  ├─ maps.rs
│  │  │  └─ assets.rs
│  │  ├─ mentions/                # alias matching + index rebuild
│  │  ├─ links/                   # [[wiki link]] index rebuild
│  │  ├─ audit/                   # world audit checks
│  │  ├─ import/
│  │  │  ├─ docx.rs
│  │  │  ├─ odt.rs
│  │  │  └─ chapters.rs           # chapter detection heuristics
│  │  ├─ export/
│  │  │  ├─ docx.rs
│  │  │  └─ styles.rs             # layout presets
│  │  └─ spell/                   # dictionary-based spell-check
│  ├─ Cargo.toml
│  └─ tauri.conf.json
├─ src/
│  ├─ routes/
│  │  ├─ +layout.ts               # ssr = false
│  │  ├─ +layout.svelte
│  │  ├─ write/                   # editor, outline, word counts
│  │  ├─ read/                    # reading view with highlights
│  │  ├─ world/                   # entries, relationships, factions, places
│  │  ├─ family/                  # family tree view
│  │  ├─ audit/                   # world audit (lite)
│  │  ├─ canon/                   # (later) who-knows-what
│  │  ├─ atlas/                   # maps
│  │  ├─ wiki/                    # wiki home, index, search
│  │  ├─ wiki/[slug]/             # wiki entry pages
│  │  └─ import/                  # import review screen
│  └─ lib/
│     ├─ data/                    # adapter.ts, tauri.ts, web.ts
│     ├─ stores/                  # Svelte 5 runes state
│     ├─ editor/
│     │  ├─ nodes/                # sceneBreak, image, (V1.5) letter, textThread
│     │  └─ extensions/           # indent.ts, wikilink.ts, mentions.ts
│     ├─ components/
│     ├─ wiki/                    # pure wiki components (infobox, backlinks, family tree)
│     ├─ templates/               # built-in entry templates (JSON)
│     ├─ themes/                  # built-in theme files
│     └─ types.ts
├─ static/
├─ svelte.config.js               # adapter-static
└─ package.json
```

---

## 4. Feature Specifications

### 4.1 Manuscript editor

- **Document model:** each chapter is stored as its own **TipTap JSON** document (not one giant manuscript). This keeps editing fast and makes outline, word counts, and mentions per-chapter. Reordering and splitting chapters are simple.
- **Node types (V1):** paragraph, heading, bullet/ordered list, blockquote, image, scene break. Marks: bold, italic, underline, small caps.
- **Plain text:** on every save, extract `plain_text` from the document. Search, word counts, and mention scanning all read from it.
- **Word count:** computed from `plain_text`. Show per-chapter and total counts in the outline; session goals can come later.
- **Autosave:** debounced save, and a snapshot to `chapter_revisions` at intervals (see schema) since the app is the only copy of the manuscript.
- **Outline sidebar:** drag-to-reorder chapters, with word count, status, and a keyboard alternative for reordering.

### 4.2 Movable blocks

- Drag handles on paragraphs and blocks (check current TipTap drag-handle extension options).
- Keyboard alternative: `Alt+↑` / `Alt+↓` moves the current block. Drag-only is not accessible.
- Rebuild the mentions index for the chapter after a move.

### 4.3 Markdown-style editing and Tab behavior (character editor and notes)

- TipTap's input rules convert markdown as you type: `- ` or `* ` becomes a bullet, `1. ` a numbered list, `# ` a heading, `> ` a quote, `**bold**`, `_italic_`. Verify the exact list against the current StarterKit.
- Content is stored as **TipTap JSON**, not raw markdown. Use a markdown extension only for paste/export.
- **Tab indents:** a custom extension binds `Tab` to `sinkListItem` inside lists and to an indent step elsewhere; `Shift-Tab` maps to `liftListItem` or outdent.
- **Accessibility requirement (keyboard trap):** if Tab always indents, keyboard-only users can't leave the editor. Therefore:
  - `Esc` releases the editor; the next `Tab` moves focus normally.
  - Optional setting to disable Tab-indenting.
  - Short hint near the editor ("Esc then Tab to leave").

### 4.4 Characters, factions, and other entries

- All world objects are **entries** with a `type` (character, faction, family, place, item, event, concept, system, other) and an optional `subtype` (e.g. `city`, `region`, `house`).
- Each entry has: name, slug, summary, a wiki-facing `body`, private `notes`, a structured `fields` JSON object (used for the wiki infobox), and an optional profile image.
- **Character building:** templates per type define the `fields` (e.g. role, age, goals, first appearance). Templates are data, so they can be extended.
- **Factions and families (groups):** entries of type `faction` or `family` (houses, clans, dynasties). Membership is a separate table (character, group, role, start/end chapter) so allegiances can change over the story. Blood and marriage ties are modeled in the family tables (section 4.9.1).

### 4.5 Connections between characters

- A `relationships` table with a typed, optionally directional link between two entries, plus an optional start/end chapter.
- **Graph view:** `@xyflow/svelte` or d3-force. With chapter ranges stored, an "as of chapter N" slider comes almost free.

### 4.6 Aliasing and finding characters in the manuscript

- Each entry has one or more **aliases** (the primary name is just the first). Fields: alias text, kind (primary/alias/nickname/title/former), `case_sensitive`, `ambiguous`.
- **Mention scanner (Rust),** run per chapter on save:
  1. Tokenize `plain_text` with Unicode word boundaries.
  2. Match aliases longest-first; handle possessives (`Mira's`, `Mira’s`) and surrounding punctuation.
  3. Respect `case_sensitive` (use it for common-word names like "Will" or "Grace").
  4. **Ambiguous aliases** (a nickname shared by two characters) are not auto-counted; surface them in a review list for the author to resolve.
  5. Write counts to `mentions` (replace that chapter's rows).
- **Mentions are derived data:** they are never anchored to fixed text positions. Highlights in the reading view are computed live with ProseMirror decorations, so the saved text is never altered.
- **Reading view:** read-only render of the chapter with mention highlights; clicking one opens the character panel.

### 4.7 Chapter breakdowns

- Structured fields per chapter: summary, POV (entry), location (entry), timeline note, notes, status (draft/revising/final).
- Computed (not manually entered): word count, and "characters present" from the mentions index.

### 4.8 Maps (2D)

- **V1:** image-backed maps. Upload or import a map image; add **pins**, **regions** (polygons), and **paths** (roads, rivers, borders), each optionally linked to an entry.
- Coordinates are **normalized 0–1** so they stay correct if the image is replaced or resized.
- Nested maps via `parent_map_id` (world → region → town).
- Suggested renderer: Leaflet in simple-coordinate mode, or SVG/Konva. Evaluate against needs.
- **Later:** freehand drawing (coastlines, rivers, terrain) stored in a `layers` JSON column; procedural generation and interiors are out of scope for now. Confirm with the client what "map building" looks like for them today, since that sets the size of this feature.

### 4.9 Wiki pages (generated from the world)

- Each entry renders as a page: title, **infobox** from `fields`, `body`, relationships, memberships, and "appears in chapters."
- **Wiki links:** typing `[[` links another entry. Links resolve through aliases, so `[[Mira]]` and `[[the Ferrywoman]]` can reach the same page. Backlinks come from the same data.
- **V1:** in-app wiki route for the author only.
- **V2 (publishing):**
  - A snapshot step filters entries by `visibility` and `reveal_chapter_id`, strips `notes`, and writes a JSON bundle.
  - A SvelteKit `adapter-static` build turns the bundle into **static pages** (a folder of HTML files, or a single offline file). No server or hosting backend is required; where the files are hosted is the author's choice.
  - Optional reader control, "I've read up to chapter N," runs client-side and hides later reveals.
- **V1 groundwork (cheap, do now):** separate `body` vs `notes`; `visibility` (default `private`); `reveal_chapter_id`; stable slugs with redirects; assets by id; pure wiki components.

### 4.9.1 Family lines (family trees)

**Data model**
- `family_links`: one row per parent → child link, with a kind (biological, adoptive, step, foster, guardian), an optional child order, and an optional chapter range (e.g. when an adoption happens).
- `sibling_links`: siblings are recorded by the writer, one row per pair of characters, with a kind (full, half, step) and no chapter range, so they are always active. This lets someone record a sibling (for example a parent's brother or sister) without inventing the parents they share. A "Suggest from shared parents" helper proposes siblings from shared parent links but only adds the ones the writer ticks.
- `partnerships`: marriages and other partnerships between two characters, with a kind, optional start/end chapter, and an end reason (divorce, death, separation, ...). Remarriage is just another row.
- Houses, clans, and dynasties are entries of type `family`. Members attach through `memberships`, so a character can belong to a house by blood, marriage, or adoption (the `role` field says which).
- Birth and death are free-text entry `fields` (`born`, `died`), since fantasy calendars aren't real dates. Structured calendars are a V1.5 item.

**Computed, never stored:** grandparents, aunts/uncles, cousins, and in-laws are derived from the rows above (parent links, partnerships and sibling links), so an uncle needs only a recorded sibling link, not a shared grandparent. Siblings are the exception: they are stored in `sibling_links` (see above), not derived. Reject links that would make someone their own ancestor.

**Tree view**
- Generational layout: parents above children, partners side by side, children beneath their parents' partnership.
- Must handle multiple partners, an unknown second parent, adoptive vs. biological links (dashed line), half-siblings, and remarriage.
- **Focus mode:** pick a character and show N generations of ancestors and descendants; optionally include spouses' families.
- **"As of chapter N" slider:** hide links and partnerships that haven't started yet (uses story order).
- Nodes show the profile image and link to the character's wiki page. Character pages show parents, partners, children, and siblings in the infobox.
- Export a tree as SVG/PNG to embed in a wiki page.
- **Layout library:** plain tree layouts (d3-hierarchy) can't handle multiple parents or partners. Evaluate a DAG layout (dagre, ELK) or a dedicated family-chart library before building a custom one.

### 4.9.2 Regions, cities, and the place hierarchy

- Places are entries of type `place` with a `subtype` (continent, region, kingdom, city, town, village, district, landmark, building, ...).
- **Containment** is `entries.parent_id` (a city inside a region inside a continent). This forms one tree; block cycles on save.
- **Place page contains:**
  - Breadcrumb (Continent › Region › City).
  - Infobox from fields (population, government, climate, founded, ruler; the ruler field links to a character).
  - "Contains" list of child places.
  - Notable residents and ruling or based-in factions, from relationships with reserved kinds such as `resident_of`, `ruler_of`, `based_in`.
  - A map snippet showing the pin or region linked to this place; clicking opens the atlas at that spot.
  - Chapters where the place appears (via the mentions index; places support aliases too, e.g. "Saltmarsh" / "the Marsh").
- **Wiki places index:** a collapsible tree of the whole hierarchy.
- **Maps link to places** through pins, regions, and `maps.entry_id` (a map of a city can be attached to that city's entry, nested via `parent_map_id`).

### 4.9.3 Other world-view features in the wiki

Based on the World section of Alhora's public features page (I haven't used the app). Proposed placement:

| Feature | Phase | Notes |
|---|---|---|
| Entry templates ("starters") | **V1** | Data-driven JSON; each defines infobox fields and prompting questions. Authors can add their own (`entry_templates`). |
| `[[wiki links]]`, hover previews, backlinks | **V1** | Backed by the `entry_links` index; broken links flagged. |
| Tags, index pages, search | **V1** | Index by type, tag, and A–Z; recently edited; full-text search over names, aliases, summaries, and bodies. |
| "Appears in chapters" and first appearance | **V1** | From the mentions index. |
| Legend vs. fact | **V1** | Handled in the belief/legend template: separate "what people believe" and "what is true" fields. |
| World Audit (lite) | **V1** | Local checks, each linking back to the problem (see below). |
| Family tree | **V1** | Section 4.9.1. |
| Place hierarchy | **V1** | Section 4.9.2. |
| Systems / rules (what magic costs, its limits) | V1.5 | Entry type `system` with structured limits. |
| Timeline and custom calendars | V1.5 | Events ordered by story time; structured birth/death dates. |
| Canvas boards and moodboards | V1.5 | Visual notes board with linked entries. |
| Story lens (who knows what) | V2 | Canon facts plus what each character and the reader knows, per chapter. |
| Series bible / companion volume | V2 | Generated from the same snapshot bundle as the published wiki. |
| Branches (what-if), journeys | Not planned | Revisit if the client asks. |

**Starter template set (V1):** character, family/house, faction, region, city, building/landmark, item/artifact, event, creature, belief/legend, concept. Add more as data files without code changes.

**World Audit (lite) checks**
- Broken `[[wiki links]]`.
- Entries never mentioned in the manuscript.
- Recurring capitalized names in the manuscript that have no entry or alias (candidates to create).
- Alias collisions (the same alias on two entries).
- Relationships, memberships, or partnerships whose end comes before their start.
- Entries with no connections at all.
- Images missing alt text.
- Findings can be dismissed (`audit_dismissals`).

### 4.10 Import (DOCX and ODT)

Import is a **one-way conversion** into the app's manuscript. There is no ongoing sync with the source file.

**Pipeline**
1. Unzip the file (both formats are zipped XML: `word/document.xml`, `content.xml`).
2. Parse to an intermediate form: paragraphs with style names, formatting runs, page breaks, alignment, footnotes, images.
3. Detect chapters.
4. **Review screen:** show proposed chapters with a confidence flag; let the user merge, split, and rename.
5. Commit chapters, rebuild plain text, word counts, and the mentions index.

**Parsing:** a small Rust parser (`zip` + `quick-xml`) covering both formats with one pipeline is preferred. Do not depend on LibreOffice being installed.

**Chapter detection (V1)**

The client's chapter headings follow the pattern **"Chapter N. Title"**, and the **introduction and epilogue are also chapters**. V1 detection is built around that.
1. **Text patterns (primary):**
   - A line starting with "Chapter" plus a number (digits, Roman numerals, or spelled-out), optionally followed by a separator (`.`, `:`, `–`) and a title, e.g. "Chapter 12. The Long Table". The number goes to `number_label` and the rest to `title`.
   - A line that is exactly "Introduction" or "Epilogue" (case-insensitive), stored with `kind = introduction` / `epilogue`. "Prologue" is recognized the same way at no extra cost.
2. **Heading styles** (Word "Heading 1", ODT outline-level headings): used to raise the confidence of a pattern match. A heading-styled line that doesn't match the patterns is flagged for review, not auto-accepted.
3. **Ignore scene breaks** (`***`, `#`); they're breaks within a chapter.

**Deferred to V3:** manuscripts whose chapters have only a title and no "Chapter N" label. That needs layout cues (a short, centered or large-font line after a page break) and a heavier review screen.

Record `import_confidence` on each chapter and log the import in `imports`.

**Cleanup:** collapse empty spacing paragraphs; keep smart quotes; keep footnotes and images; keep simple tables; drop comments (or import them as notes; decide when tuning on real files).

**Tracked changes:** treated as a single batch. All tracked changes are accepted into the text, and the import records that the file contained them (`imports.tracked_changes_found`) so the review screen can show a notice. There is no per-change tracked-changes model in V1.

**Tuning:** collect 3–4 of the client's real manuscripts before tuning heuristics.

**Out of scope for V1:** re-importing an updated file and merging.

### 4.11 DOCX export

Export is the easy direction because the app controls the source structure.

- Walk the chapter documents and emit DOCX. Evaluate the `docx-rs` crate (backend) versus the `docx` npm library (frontend) for current maintenance and features.
- **Mapping:** paragraphs and marks map directly; chapter titles use real **Heading 1** styles (this powers Word's navigation pane/TOC and helps re-import); each chapter starts on a new page; scene breaks become a centered ornament paragraph; footnotes become real Word footnotes; images are embedded.
- **Custom blocks** (letters, text threads) have no Word equivalent; export as styled, indented paragraph groups.
- **Options:** whole book or selected chapters; title page; automatic table of contents; layout preset (standard manuscript: Times 12pt, double spacing, 1" margins, or a simple clean style); handling of author notes (drop or export as comments).
- **Chapter headings** are written as `Chapter N. Title` (from `number_label` + `title`); the introduction and epilogue use their own titles. All use Heading 1.
- **ODT export** is deferred to V2 or V3; converters are separate modules, so it can be added without restructuring.
- **Expectations:** import-then-export will not reproduce the original file's styling. Mentions and highlights are app-only and are never written to the file.
- **Automated test:** import a file, export it, import the result. The chapter list and text should match. Also open exports in Word, LibreOffice, and Google Docs.

### 4.12 Autocorrect, spell-check, and glossary

- **Autocorrect:** TipTap's Typography extension (smart quotes, em dashes, ellipses).
- **Spell-check:** webview spell-check differs per OS. A Rust dictionary-based checker (Hunspell-compatible) gives consistent results. Grammar correction is out of scope.
- **Glossary / personal dictionary:** terms with optional definitions. Entry names and aliases feed the dictionary automatically, so "Mira" is never flagged. Autocorrect must never alter glossary terms.

### 4.13 Images and scene breaks

- **Assets:** files stored in the app folder; metadata in `assets`; referenced everywhere by id. Alt text is required before export (EPUB accessibility needs it).
- **Character profile image:** a field on the entry. **Inline images:** a manuscript node.
- **Scene break:** a custom node with a style attribute (`***`, a fleuron, or an image asset). It exports to DOCX now and to EPUB/print later.

### 4.14 Themes

- UI built on **CSS variables** (colors, fonts, spacing). A theme is a JSON/CSS file in the app's data folder, loaded at startup, so new themes require no code changes.
- Ship light, dark, and high-contrast first.
- **Keep two concepts separate:** *app themes* (how the editor looks) and *book styles* (how the finished book looks).
- Built-in theme editor

### 4.15 "Where you are" progress view

- A simple progress view: current chapter and position, percent complete (by words), per-chapter and total word counts, and an **estimated** page count from words-per-page and a chosen trim size. Label as approximate.
- The rendered "how will the book look" preview (e-reader and print) is V2; see section 4.16.

### 4.16 E-reader and print formatting (V2)

*Deferred to V2 per the client. V1 still stores what this needs: chapter structure, images with alt text, and scene-break nodes.*

- **Book style config:** one JSON config per book (fonts, chapter openers, scene-break ornament, drop caps, trim size) that feeds the preview, EPUB, and print output. (In V1, DOCX export uses its own small layout presets; see 4.11.)
- **EPUB (V2):** zipped XHTML + CSS generated from the chapter documents. Moderate effort.
- **Print PDF (V2):** the hardest piece (trim sizes, bleed, gutters from page count, embedded fonts, widows/orphans, running heads). Tauri's webviews paginate differently per OS, so browser printing is unreliable. Embedding **Typst** is the likely route; verify before committing.
- **Page preview:** the e-reader and print preview ships with this phase. Exact pagination needs the same layout engine as print, so any earlier preview would only be approximate.

---

## 5. Multi-Book Worlds (V2)

The goal: one app handles the whole world-building process across multiple books.

**Already in the V1 schema**
- `worlds` is the top-level container; `books` belong to a world; `chapters` belong to a book.
- Entries, aliases, relationships, memberships, maps, glossary, and assets belong to the **world**, so they are shared by all books.
- V1 simply auto-creates one world with one book. No data migration is needed to add more books.
- **Series and standalone books (migration 0017):** each book is its own world by default, so characters belong to that book alone. A world is a **series** when `worlds.is_series = 1` (set for every world that already held two or more books, and by "Start new series with this book" for a one-book world). The series name is `worlds.name`. The shelf groups series and standalone books; deleting a standalone book deletes its whole world (confirmed first). **Join a series / Combine with another standalone book** (built; the schema is unchanged) moves a book that is alone in its world (a named series of one counts, and its series name is dropped) into another world: into an existing series, or into another standalone book, which becomes a named series. A review step lists entries of the same type whose name or alias matches one in the series; nothing merges unless the author chooses it (default: keep separate). A merge keeps the series entry's name, summary, fields, image and group, appends the incoming body under a `From <book title>` divider, folds aliases and tags, and re-points every reference to the series entry; differing relationship, membership and partnership rows are both kept, and a forced family or sibling link collapses and notes differing values. It refuses conflicting book states and family or place loops. Unique clashes are resolved without loss: a slug gets a suffix and a redirect, a glossary term becomes `term (<book title>)`, tags are folded, and a second default calendar is demoted. Commands: `preview_join_cmd` and `join_series_cmd`. The desktop writes a safety backup first; the web build runs the join as one transaction and leaves a backup note linking to the Backup page. **Leave a series** (built) is the reverse: a book in a world of two or more books moves into a new standalone world named after its title, with `is_series = 0`; the remaining books are renumbered and the series keeps all its originals. The book takes a copy (new ids) of what it uses: the entries it mentions or uses as POV or location, or that have a state for it, with their aliases, tags, groups, templates and pictures; relationships, memberships, family, sibling and partnership links only when both ends go along; the maps, glossary terms and calendars it references (and the timeline events and facts tied to its chapters or only to copied entries); and the images embedded in its text, entries and style. The book's own references (chapter links, POV, location, states, cover, scene-break ornaments) are re-pointed at the copies. Not carried: links to characters the book does not use, audit dismissals, boards and saved view layouts. An infobox field that links to an uncopied character is emptied, and a link to an uncopied character in the text becomes plain text (a `[[typed]]` link only in entry text; manuscript prose is never edited). Series rows bounded by the departing chapters become open-ended: a relationship that began in the book starts from the beginning, one that ended in it has no end, and a fact or reveal set in it is no longer tied to a chapter; nothing is deleted. Leaving and later rejoining the same series does not undo the leave: the copies come back as new entries, and the join review matches them by name to merge or keep separate; a merge appends the book's text again under a `From <book title>` divider, so a round trip duplicates text (merge only if you want that). Commands: `leave_series_cmd` (one transaction, no dry run). The desktop writes a safety backup first; the web build has no zip backup and leaves a note linking to the Backup page. On the desktop the copy of an image shares the original's file (the leave copies no files), so deleting an image keeps the file while another image record still names it; on the web each world has its own copy of the bytes. See `docs/superpowers/specs/2026-12-20-book-series-design.md`.

**What V2 adds**
- **World home screen:** list books in a world; book switcher.
- **Cross-book ordering:** define story order as `(books.series_order, chapters.position)`. Relationship/membership ranges and "as of chapter N" use this ordering. (In-world chronology that differs from publication order can be added via a timeline table.)
- **Series-wide mentions and appearances:** mentions are already per chapter, so "appears in" aggregates across books with no schema change.
- **Per-book entry state:** an `entry_book_states` table (entry, book, role, summary) for how a character looks in a specific book (e.g. status at the start of book 2).
- **Series-wide reveal points:** `reveal_chapter_id` already works across books.
- **Shared resources:** glossary and themes apply at world level; back matter can be reused.
- **Built-in theme editor:** Built-in editor to create themes with color selectors and preview of changes

---

## 6. Key Decisions and Risks

| Topic | Decision / Risk |
|---|---|
| Document storage | One TipTap JSON document per chapter. |
| Mentions | Derived data; rebuild per chapter on save; never anchored to fixed positions. |
| Alias matching | Word boundaries, possessives, case-sensitive flag for common words, ambiguous aliases go to a review list. |
| Tab key | Indents, but `Esc` then `Tab` must exit (keyboard-trap avoidance). |
| Import | One-way; review screen is required because chapter detection is heuristic. |
| Chapter labels | V1 detects `Chapter N. Title`, Introduction, and Epilogue; title-only chapters are V3. |
| Export | DOCX only through V1; ODT export deferred to V2/V3; converters live in separate modules so EPUB/PDF can be added in V2. |
| Print/PDF | V2. Largest technical risk; plan as its own phase; evaluate Typst. |
| Maps | Smallest useful version first (image + pins/regions); confirm client expectations. |
| Spoilers | Schema fields exist from V1 (`visibility`, `reveal_chapter_id`); filtering logic arrives with publishing in V2. |
| Data loss | The app holds the only copy of the manuscript: use autosave, revisions, and an export/backup option. |
| Family trees | Parent links, partnerships and sibling links are stored (siblings are entered directly, with suggestions from shared parents); grandparents, aunts/uncles, cousins, and in-laws are computed. Layout needs a DAG or family-tree library (evaluate dagre, ELK, or a dedicated family-chart library). |
| Place hierarchy | One containment tree via `entries.parent_id`; block cycles; maps attach to places via pins, regions, and `maps.entry_id`. |
| Wiki scope | V1 wiki is author-only: templates, links, backlinks, tags, search, family tree, places, and a lite audit. Systems, timelines, canvas, and story lens are deferred. |
| Offline-first | No network dependency; V1 has a manual local backup only. Cloud backup/sync is V3 or V4. |
| Libraries | Verify current capabilities of TipTap extensions, DOCX crates/libraries, Typst integration, and spell-check options before committing. |

---

## 7. Database Schema (SQLite)

### Diagrams

Both diagrams are Mermaid, so they render on GitHub and in VS Code (with a Mermaid extension). Standalone copies: `database-overview.mermaid` and `database-diagram.mermaid`.

**Overview:** tables grouped by purpose. Solid arrows are foreign-key ownership; dashed arrows are optional links.

```mermaid
flowchart LR
    subgraph CORE["Containers"]
        worlds["worlds"] --> books["books"]
        books --> book_styles["book_styles"]
        books --> imports["imports"]
    end

    subgraph MS["Manuscript"]
        chapters["chapters<br/>TipTap JSON, word count"] --> revisions["chapter_revisions"]
    end

    subgraph EN["World entries"]
        entries["entries<br/>character, faction, family, place, ...<br/>places nest via parent_id"]
        entries --> aliases["aliases"]
        entries --> redirects["slug_redirects"]
        templates["entry_templates"] --> entries
    end

    subgraph CN["Connections"]
        relationships["relationships"]
        family["family_links<br/>parent to child"]
        partners["partnerships"]
        members["memberships<br/>character to faction or family"]
    end

    subgraph MP["Maps"]
        maps["maps"] --> pins["map_pins"]
        maps --> regions["map_regions"]
        maps --> paths["map_paths"]
    end

    subgraph WK["Wiki helpers"]
        tags["tags"] --> entry_tags["entry_tags"]
        links["entry_links<br/>[[wiki links]]"]
    end

    subgraph SP["Support"]
        assets["assets"]
        glossary["glossary_terms"]
        audit["audit_dismissals"]
        settings["settings"]
    end

    books --> chapters
    worlds --> entries
    worlds --> maps
    chapters --> mentions["mentions<br/>derived index"]
    entries --> mentions
    entries --> CN
    entries --> links
    entries --> entry_tags
    entries -.-> MP
    chapters -.->|POV, location| entries
    assets -.-> entries
    assets -.-> maps
```

**Detailed ER diagram:** every table, key columns, and relationships. Chapter start/end/reveal references are omitted for readability.

```mermaid
erDiagram
    %% Simplified overview. Key columns only. Every world-level table (assets, tags,
    %% glossary_terms, entry_templates, relationships, audit_dismissals, ...) also carries world_id. Chapter start/end/reveal references
    %% (relationships, family_links, partnerships, memberships, entries) are omitted for readability.

    worlds {
        text id PK
        text name
    }
    books {
        text id PK
        text world_id FK
        text title
        int series_order
    }
    chapters {
        text id PK
        text book_id FK
        int position
        text kind
        text number_label
        text title
        int word_count
    }
    chapter_revisions {
        text id PK
        text chapter_id FK
    }
    imports {
        text id PK
        text book_id FK
    }
    book_styles {
        text book_id PK
        text config
    }
    entries {
        text id PK
        text world_id FK
        text type
        text subtype
        text name
        text slug
        text parent_id FK
        text template_id FK
        text profile_asset_id FK
    }
    entry_templates {
        text id PK
        text type
    }
    aliases {
        text id PK
        text entry_id FK
        text alias
    }
    mentions {
        text chapter_id PK
        text entry_id PK
        int mention_count
    }
    relationships {
        text id PK
        text from_entry_id FK
        text to_entry_id FK
        text kind
    }
    family_links {
        text id PK
        text parent_id FK
        text child_id FK
        text kind
    }
    partnerships {
        text id PK
        text entry_a_id FK
        text entry_b_id FK
        text kind
    }
    memberships {
        text id PK
        text character_id FK
        text group_id FK
        text role
    }
    maps {
        text id PK
        text world_id FK
        text parent_map_id FK
        text entry_id FK
        text image_asset_id FK
    }
    map_pins {
        text id PK
        text map_id FK
        text entry_id FK
        real x
        real y
    }
    map_regions {
        text id PK
        text map_id FK
        text entry_id FK
    }
    map_paths {
        text id PK
        text map_id FK
        text entry_id FK
    }
    assets {
        text id PK
        text world_id FK
        text alt_text
    }
    tags {
        text id PK
        text name
    }
    entry_tags {
        text entry_id PK
        text tag_id PK
    }
    entry_links {
        text source_entry_id PK
        text target_entry_id FK
        text target_text PK
    }
    slug_redirects {
        text old_slug PK
        text entry_id FK
    }
    glossary_terms {
        text id PK
        text term
    }
    audit_dismissals {
        text check_id PK
        text subject_key PK
    }
    settings {
        text key PK
        text value
    }

    worlds ||--o{ books : "has"
    worlds ||--o{ entries : "has"
    worlds ||--o{ maps : "has"

    books ||--o{ chapters : "contains"
    books ||--o| book_styles : "styled by"
    books ||--o{ imports : "imported via"
    imports |o--o{ chapters : "created"
    chapters ||--o{ chapter_revisions : "snapshots"
    chapters ||--o{ mentions : "scanned into"

    entries ||--o{ mentions : "appears in"
    entries ||--o{ aliases : "known as"
    entries ||--o{ slug_redirects : "old slugs"
    entries |o--o{ entries : "contains"
    entry_templates |o--o{ entries : "template for"
    assets |o--o{ entries : "profile image"
    entries |o--o{ chapters : "POV or location"

    entries ||--o{ relationships : "from"
    entries ||--o{ relationships : "to"
    entries ||--o{ family_links : "parent"
    entries ||--o{ family_links : "child"
    entries ||--o{ partnerships : "partner A"
    entries ||--o{ partnerships : "partner B"
    entries ||--o{ memberships : "character"
    entries ||--o{ memberships : "group"

    entries ||--o{ entry_tags : "tagged"
    tags ||--o{ entry_tags : "applied"
    entries ||--o{ entry_links : "links from"
    entries |o--o{ entry_links : "links to"

    maps ||--o{ map_pins : "has"
    maps ||--o{ map_regions : "has"
    maps ||--o{ map_paths : "has"
    maps |o--o{ maps : "contains"
    assets |o--o{ maps : "image"
    entries |o--o{ maps : "depicted by"
    entries |o--o{ map_pins : "linked to"
    entries |o--o{ map_regions : "linked to"
    entries |o--o{ map_paths : "linked to"
```


**Conventions**
- IDs are `TEXT` UUIDs generated in Rust (UUID v7 sorts by creation time).
- Timestamps are ISO 8601 UTC strings; the application sets `updated_at`.
- Enable foreign keys on every connection: `PRAGMA foreign_keys = ON;`
- Rich text (`content`, `body`, `notes`) is TipTap JSON stored as `TEXT`.
- Some tables reference tables defined later (e.g. `chapters` ↔ `entries`). SQLite allows this; checks happen at write time.
- Chapter ordering uses `position` without a UNIQUE constraint (SQLite can't defer unique checks). Renumber positions inside a single transaction when reordering.
- Coordinates on maps are normalized 0–1.
- Where noted, "type consistency" (e.g. a membership's `character_id` must point to a `character`) is enforced in application code or with triggers.

```sql
PRAGMA foreign_keys = ON;

-- ---------------------------------------------------------------
-- Containers
-- ---------------------------------------------------------------

CREATE TABLE worlds (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL,              -- the series name when is_series = 1
  is_series   INTEGER NOT NULL DEFAULT 0, -- 1 = a series (migration 0017); 0 = a standalone book's own world
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL
);

CREATE TABLE books (
  id            TEXT PRIMARY KEY,
  world_id      TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  title         TEXT NOT NULL,
  subtitle      TEXT,
  author        TEXT,
  series_order  INTEGER NOT NULL DEFAULT 1,   -- order of books within the world
  language      TEXT NOT NULL DEFAULT 'en',
  trim_size     TEXT NOT NULL DEFAULT '5x8',  -- used for page estimates
  created_at    TEXT NOT NULL,
  updated_at    TEXT NOT NULL
);
CREATE INDEX idx_books_world ON books(world_id, series_order);

-- ---------------------------------------------------------------
-- Assets (images). Files live on disk in the app folder.
-- ---------------------------------------------------------------

CREATE TABLE assets (
  id          TEXT PRIMARY KEY,
  world_id    TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  rel_path    TEXT NOT NULL,                  -- path inside the app data folder
  file_name   TEXT NOT NULL,
  mime_type   TEXT NOT NULL,
  byte_size   INTEGER NOT NULL,
  sha256      TEXT NOT NULL,
  width       INTEGER,
  height      INTEGER,
  alt_text    TEXT NOT NULL DEFAULT '',       -- required before export (app-level check)
  created_at  TEXT NOT NULL
);
CREATE INDEX idx_assets_world ON assets(world_id);
CREATE INDEX idx_assets_hash  ON assets(world_id, sha256);

-- ---------------------------------------------------------------
-- Entry templates (built-in ones ship as JSON files; this table holds the author's own)
-- ---------------------------------------------------------------
CREATE TABLE entry_templates (
  id          TEXT PRIMARY KEY,
  world_id    TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  type        TEXT NOT NULL,
  name        TEXT NOT NULL,
  definition  TEXT NOT NULL,                  -- JSON: field definitions, prompts, section order
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL
);
CREATE INDEX idx_templates_world ON entry_templates(world_id, type);

-- ---------------------------------------------------------------
-- World entries (characters, factions, places, ...)
-- ---------------------------------------------------------------

CREATE TABLE entries (
  id                 TEXT PRIMARY KEY,
  world_id           TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  type               TEXT NOT NULL
                       CHECK (type IN ('character','faction','family','place','item','event','concept','system','other')),
  name               TEXT NOT NULL,
  slug               TEXT NOT NULL,
  subtype            TEXT,                         -- e.g. region, city, village, landmark; house, clan
  parent_id          TEXT REFERENCES entries(id) ON DELETE SET NULL,   -- containment (city in region); cycles blocked in app code
  template_id        TEXT REFERENCES entry_templates(id) ON DELETE SET NULL,
  summary            TEXT,
  body               TEXT NOT NULL DEFAULT '{}',   -- wiki-facing rich text (TipTap JSON)
  notes              TEXT NOT NULL DEFAULT '{}',   -- private author notes; never published
  fields             TEXT NOT NULL DEFAULT '{}',   -- JSON object for the infobox (role, age, ...)
  profile_asset_id   TEXT REFERENCES assets(id) ON DELETE SET NULL,
  visibility         TEXT NOT NULL DEFAULT 'private'
                       CHECK (visibility IN ('private','unlisted','public')),   -- unused in V1
  reveal_chapter_id  TEXT REFERENCES chapters(id) ON DELETE SET NULL,           -- unused in V1
  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL,
  UNIQUE (world_id, slug)
);
CREATE INDEX idx_entries_world_type ON entries(world_id, type);
CREATE INDEX idx_entries_name       ON entries(world_id, name COLLATE NOCASE);
CREATE INDEX idx_entries_parent ON entries(parent_id);

-- Old slugs kept after a rename so links don't break.
CREATE TABLE slug_redirects (
  world_id   TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  old_slug   TEXT NOT NULL,
  entry_id   TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  PRIMARY KEY (world_id, old_slug)
);

CREATE TABLE aliases (
  id              TEXT PRIMARY KEY,
  entry_id        TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  alias           TEXT NOT NULL,
  kind            TEXT NOT NULL DEFAULT 'alias'
                    CHECK (kind IN ('primary','alias','nickname','title','former')),
  case_sensitive  INTEGER NOT NULL DEFAULT 0 CHECK (case_sensitive IN (0,1)),
  ambiguous       INTEGER NOT NULL DEFAULT 0 CHECK (ambiguous IN (0,1)),  -- needs manual review
  UNIQUE (entry_id, alias)
);
CREATE INDEX idx_aliases_lookup ON aliases(alias COLLATE NOCASE);

-- ---------------------------------------------------------------
-- Manuscript
-- ---------------------------------------------------------------

CREATE TABLE chapters (
  id                 TEXT PRIMARY KEY,
  book_id            TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
  position           INTEGER NOT NULL,            -- 1-based order within the book
  kind               TEXT NOT NULL DEFAULT 'chapter'
                       CHECK (kind IN ('front_matter','part','prologue','introduction','chapter','epilogue','back_matter')),
  number_label       TEXT,                        -- the N in "Chapter N"; NULL for introduction/epilogue
  title              TEXT NOT NULL DEFAULT '',
  content            TEXT NOT NULL DEFAULT '{}',  -- TipTap JSON
  plain_text         TEXT NOT NULL DEFAULT '',    -- derived: search, word count, mention scanning
  word_count         INTEGER NOT NULL DEFAULT 0,  -- derived

  -- chapter breakdown
  summary            TEXT,
  pov_entry_id       TEXT REFERENCES entries(id) ON DELETE SET NULL,
  location_entry_id  TEXT REFERENCES entries(id) ON DELETE SET NULL,
  timeline_note      TEXT,
  notes              TEXT NOT NULL DEFAULT '{}',
  status             TEXT NOT NULL DEFAULT 'draft'
                       CHECK (status IN ('draft','revising','final')),

  import_id          TEXT REFERENCES imports(id) ON DELETE SET NULL,
  import_confidence  REAL,                        -- 0..1 from chapter detection

  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL
);
CREATE INDEX idx_chapters_book ON chapters(book_id, position);

-- Periodic snapshots: the app holds the only copy of the manuscript.
CREATE TABLE chapter_revisions (
  id          TEXT PRIMARY KEY,
  chapter_id  TEXT NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
  content     TEXT NOT NULL,
  word_count  INTEGER NOT NULL,
  reason      TEXT NOT NULL DEFAULT 'auto'
                CHECK (reason IN ('auto','manual','pre_import','pre_restore')),
  created_at  TEXT NOT NULL
);
CREATE INDEX idx_revisions_chapter ON chapter_revisions(chapter_id, created_at);

CREATE TABLE imports (
  id             TEXT PRIMARY KEY,
  book_id        TEXT NOT NULL REFERENCES books(id) ON DELETE CASCADE,
  source_name    TEXT NOT NULL,                   -- original file name
  format         TEXT NOT NULL CHECK (format IN ('docx','odt')),
  chapter_count  INTEGER NOT NULL,
  tracked_changes_found INTEGER NOT NULL DEFAULT 0,   -- tracked changes accepted on import
  imported_at    TEXT NOT NULL
);

-- ---------------------------------------------------------------
-- Derived index: where each entry appears (rebuilt per chapter on save)
-- ---------------------------------------------------------------

CREATE TABLE mentions (
  chapter_id    TEXT NOT NULL REFERENCES chapters(id) ON DELETE CASCADE,
  entry_id      TEXT NOT NULL REFERENCES entries(id)  ON DELETE CASCADE,
  mention_count INTEGER NOT NULL,
  first_offset  INTEGER,                          -- character offset in plain_text (approximate)
  PRIMARY KEY (chapter_id, entry_id)
);
CREATE INDEX idx_mentions_entry ON mentions(entry_id);

-- ---------------------------------------------------------------
-- Connections
-- ---------------------------------------------------------------

CREATE TABLE relationships (
  id                 TEXT PRIMARY KEY,
  world_id           TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  from_entry_id      TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  to_entry_id        TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  kind               TEXT NOT NULL,               -- e.g. sibling, mentor, rival, ally
  label              TEXT,                        -- free-text display label
  directional        INTEGER NOT NULL DEFAULT 1 CHECK (directional IN (0,1)),
  description        TEXT,
  start_chapter_id   TEXT REFERENCES chapters(id) ON DELETE SET NULL,   -- NULL = from the start
  end_chapter_id     TEXT REFERENCES chapters(id) ON DELETE SET NULL,   -- NULL = ongoing
  visibility         TEXT NOT NULL DEFAULT 'private'
                       CHECK (visibility IN ('private','unlisted','public')),
  reveal_chapter_id  TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  created_at         TEXT NOT NULL,
  CHECK (from_entry_id <> to_entry_id)
);
CREATE INDEX idx_rel_from ON relationships(from_entry_id);
CREATE INDEX idx_rel_to   ON relationships(to_entry_id);

-- Group membership over time (factions, and families/houses). Type consistency
-- (character -> faction/family) is enforced in application code or by triggers.
CREATE TABLE memberships (
  id                TEXT PRIMARY KEY,
  character_id      TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  group_id          TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,   -- a faction or family entry
  role              TEXT,
  rank              TEXT,
  start_chapter_id  TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  end_chapter_id    TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  notes             TEXT,
  CHECK (character_id <> group_id)
);
CREATE INDEX idx_memberships_char    ON memberships(character_id);
CREATE INDEX idx_memberships_group   ON memberships(group_id);

-- ---------------------------------------------------------------
-- Family structure, tags, wiki links, and audit
-- ---------------------------------------------------------------
-- One row per parent -> child link. Grandparents, cousins and in-laws are
-- computed from these rows (and sibling_links, below), never stored.
CREATE TABLE family_links (
  id                TEXT PRIMARY KEY,
  parent_id         TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  child_id          TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  kind              TEXT NOT NULL DEFAULT 'biological'
                      CHECK (kind IN ('biological','adoptive','step','foster','guardian')),
  child_order       INTEGER,                                          -- display order among siblings
  start_chapter_id  TEXT REFERENCES chapters(id) ON DELETE SET NULL,  -- e.g. when an adoption happens
  end_chapter_id    TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  notes             TEXT,
  CHECK (parent_id <> child_id),
  UNIQUE (parent_id, child_id)
);
CREATE INDEX idx_family_parent ON family_links(parent_id);
CREATE INDEX idx_family_child  ON family_links(child_id);

-- Siblings are recorded by the writer, one row per unordered pair
-- (entry_a_id < entry_b_id), always active (no chapter range).
CREATE TABLE sibling_links (
  id         TEXT PRIMARY KEY,
  entry_a_id TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  entry_b_id TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  kind       TEXT NOT NULL DEFAULT 'full' CHECK (kind IN ('full','half','step')),
  notes      TEXT,
  CHECK (entry_a_id < entry_b_id),
  UNIQUE (entry_a_id, entry_b_id)
);
CREATE INDEX idx_sibling_links_b ON sibling_links(entry_b_id);

-- Writer-made groups of entries inside one type (e.g. a family of characters) in the World > Entries list.
-- An entry is in at most one group (entries.group_id, SET NULL when the group is deleted); sort_order is the
-- group's position among that type's groups. Position of entries inside and across groups is entries.sort_order.
CREATE TABLE entry_groups (
  id         TEXT PRIMARY KEY,
  world_id   TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  entry_type TEXT NOT NULL,
  name       TEXT NOT NULL,
  sort_order INTEGER NOT NULL,
  collapsed  INTEGER NOT NULL DEFAULT 0
);
-- plus: ALTER TABLE entries ADD COLUMN group_id TEXT REFERENCES entry_groups(id) ON DELETE SET NULL;

-- Marriages and other partnerships. Remarriage is simply another row.
CREATE TABLE partnerships (
  id                TEXT PRIMARY KEY,
  entry_a_id        TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  entry_b_id        TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  kind              TEXT NOT NULL DEFAULT 'marriage'
                      CHECK (kind IN ('marriage','partnership','betrothal','other')),
  start_chapter_id  TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  end_chapter_id    TEXT REFERENCES chapters(id) ON DELETE SET NULL,
  end_reason        TEXT CHECK (end_reason IN ('divorce','death','separation','annulment','other')),
  notes             TEXT,
  CHECK (entry_a_id <> entry_b_id)
);
CREATE INDEX idx_partner_a ON partnerships(entry_a_id);
CREATE INDEX idx_partner_b ON partnerships(entry_b_id);

CREATE TABLE tags (
  id        TEXT PRIMARY KEY,
  world_id  TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  name      TEXT NOT NULL COLLATE NOCASE,
  UNIQUE (world_id, name)
);

CREATE TABLE entry_tags (
  entry_id  TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  tag_id    TEXT NOT NULL REFERENCES tags(id)    ON DELETE CASCADE,
  PRIMARY KEY (entry_id, tag_id)
);

-- Derived index of [[wiki links]] inside entry bodies (rebuilt when a body is saved).
-- A NULL target means a broken link.
CREATE TABLE entry_links (
  source_entry_id  TEXT NOT NULL REFERENCES entries(id) ON DELETE CASCADE,
  target_entry_id  TEXT REFERENCES entries(id) ON DELETE SET NULL,
  target_text      TEXT NOT NULL,             -- the text as typed inside [[ ]]
  PRIMARY KEY (source_entry_id, target_text)
);
CREATE INDEX idx_entry_links_target ON entry_links(target_entry_id);

-- Findings the author has chosen to silence in the world audit.
CREATE TABLE audit_dismissals (
  world_id      TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  check_id      TEXT NOT NULL,                -- e.g. 'unmentioned_entry'
  subject_key   TEXT NOT NULL,                -- id or text the finding is about
  dismissed_at  TEXT NOT NULL,
  PRIMARY KEY (world_id, check_id, subject_key)
);

-- ---------------------------------------------------------------
-- Maps (2D, image-backed; all coordinates normalized 0..1)
-- ---------------------------------------------------------------

CREATE TABLE maps (
  id               TEXT PRIMARY KEY,
  world_id         TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  name             TEXT NOT NULL,
  parent_map_id    TEXT REFERENCES maps(id) ON DELETE SET NULL,   -- world -> region -> town
  entry_id         TEXT REFERENCES entries(id) ON DELETE SET NULL,   -- the place this map depicts
  image_asset_id   TEXT REFERENCES assets(id) ON DELETE SET NULL,
  scale_note       TEXT,
  layers           TEXT NOT NULL DEFAULT '{}',                    -- reserved: future drawn vector layers
  created_at       TEXT NOT NULL,
  updated_at       TEXT NOT NULL
);
CREATE INDEX idx_maps_world ON maps(world_id);

CREATE TABLE map_pins (
  id        TEXT PRIMARY KEY,
  map_id    TEXT NOT NULL REFERENCES maps(id) ON DELETE CASCADE,
  entry_id  TEXT REFERENCES entries(id) ON DELETE SET NULL,
  label     TEXT NOT NULL,
  x         REAL NOT NULL CHECK (x BETWEEN 0 AND 1),
  y         REAL NOT NULL CHECK (y BETWEEN 0 AND 1),
  icon      TEXT
);
CREATE INDEX idx_pins_map ON map_pins(map_id);

CREATE TABLE map_regions (
  id        TEXT PRIMARY KEY,
  map_id    TEXT NOT NULL REFERENCES maps(id) ON DELETE CASCADE,
  entry_id  TEXT REFERENCES entries(id) ON DELETE SET NULL,
  label     TEXT NOT NULL,
  points    TEXT NOT NULL,                    -- JSON [[x,y],...]
  fill      TEXT
);
CREATE INDEX idx_regions_map ON map_regions(map_id);

CREATE TABLE map_paths (
  id        TEXT PRIMARY KEY,
  map_id    TEXT NOT NULL REFERENCES maps(id) ON DELETE CASCADE,
  entry_id  TEXT REFERENCES entries(id) ON DELETE SET NULL,
  label     TEXT,
  kind      TEXT NOT NULL DEFAULT 'road'
              CHECK (kind IN ('road','river','border','route','other')),
  points    TEXT NOT NULL,                    -- JSON [[x,y],...]
  style     TEXT
);
CREATE INDEX idx_paths_map ON map_paths(map_id);

-- ---------------------------------------------------------------
-- Glossary / personal dictionary
-- ---------------------------------------------------------------

CREATE TABLE glossary_terms (
  id                      TEXT PRIMARY KEY,
  world_id                TEXT NOT NULL REFERENCES worlds(id) ON DELETE CASCADE,
  term                    TEXT NOT NULL,
  definition              TEXT,
  ignore_spellcheck       INTEGER NOT NULL DEFAULT 1 CHECK (ignore_spellcheck IN (0,1)),
  protect_from_autocorrect INTEGER NOT NULL DEFAULT 1 CHECK (protect_from_autocorrect IN (0,1)),
  created_at              TEXT NOT NULL,
  UNIQUE (world_id, term)
);

-- ---------------------------------------------------------------
-- Book style (per book) and app settings
-- ---------------------------------------------------------------

-- JSON config: trim size, fonts, chapter opener style, scene-break ornament,
-- drop caps, etc. Created in V1 (trim size drives page estimates); feeds the
-- preview, EPUB and print output in V2.
CREATE TABLE book_styles (
  book_id     TEXT PRIMARY KEY REFERENCES books(id) ON DELETE CASCADE,
  config      TEXT NOT NULL DEFAULT '{}',
  updated_at  TEXT NOT NULL
);

-- Key/value app settings (active theme id, tab-indent on/off, etc.).
-- Themes themselves are files, not rows.
CREATE TABLE settings (
  key    TEXT PRIMARY KEY,
  value  TEXT NOT NULL
);
```

### Notes on the schema

- **Mention rebuilds:** on save, delete the chapter's `mentions` rows and insert fresh ones in one transaction. When an alias is added or edited, rescan all chapters in the world.
- **Wiki "appears in chapters":** join `mentions` to `chapters` ordered by `(books.series_order, chapters.position)`.
- **"As of chapter N":** compare chapter order using the same `(series_order, position)` ordering; `NULL` start means "from the beginning," `NULL` end means "ongoing."
- **Entry deletion:** foreign keys on chapter breakdowns, pins, and regions use `ON DELETE SET NULL` so deleting an entry never deletes manuscript content.
- **Full-text search:** add an FTS5 index over `chapters.plain_text` and `entries.name/summary` in a later migration.
- **Family tree queries:** load a character's `family_links`, `partnerships` and `sibling_links` with a recursive CTE to a depth limit, then compute grandparents, aunts/uncles, cousins, and in-laws in Rust (siblings are stored, not computed). Reject links that would make someone their own ancestor.
- **Place hierarchy:** `entries.parent_id` forms the containment tree; use a recursive CTE for breadcrumbs and "contains" lists, and reject cycles on save.
- **Wiki links:** rebuild an entry's `entry_links` rows whenever its `body` is saved. Resolve `[[text]]` through names, aliases, and slug redirects; unresolved links keep a NULL target and show up in the audit.
- **Tags** are world-level. **Audit dismissals** let the author silence one specific finding.
- **V2 additions** (not in the V1 migration): `entry_book_states` (entry_id, book_id, role, summary) for per-book character state, and an optional timeline table for in-world chronology.

---

## 8. Roadmap

**V1 build order**
1. Project scaffold, database and migrations (world + book auto-created), adapter layer.
2. Chapters, TipTap editor, outline, word counts, autosave and revisions.
3. DOCX/ODT import with chapter detection and review screen.
4. Entries, characters, aliases, and the mention scanner.
5. Reading view with highlights; character panel.
6. Relationships, factions, and the graph view.
7. Chapter breakdowns.
8. Glossary, autocorrect/spell-check, Tab/markdown behavior, movable blocks.
9. Images and scene breaks.
10. Themes and the progress view.
11. DOCX export.
12. 2D maps (image, pins, regions, paths).
13. In-app wiki pages (templates, `[[links]]` and backlinks, tags, index and search).
14. Family tree (parent links, partnerships, tree view).
15. Place hierarchy and place pages.
16. World audit (lite).
17. Local backup and restore (zip of database and assets).

**V1.5:** custom blocks (letters, text threads), systems/rules, timeline and calendars, canvas boards.

**V2:** book-style config, EPUB and print PDF with e-reader/print preview, publishable wiki as static pages with spoiler controls, story lens (who knows what), series bible, multi-book world management; ODT export (V2 or V3).

**V3+:** title-only chapter detection (no "Chapter N"), ODT export if not yet done, cloud backup/sync (V3 or V4).

---

## 9. Client Answers and Open Questions

**Answered (incorporated above)**
1. Chapter headings are "Chapter N. Title"; the introduction and epilogue are also chapters. Title-only chapters are V3. (4.10)
3. E-reader and PDF formatting and preview: V2. (4.15, 4.16, roadmap)
4. ODT export: V2 or V3. (4.11)
5. Tracked changes in imports: treated as a single batch, accepted on import and recorded once. *Interpretation of "a single tracked change"; adjust if the client meant something else.* (4.10)
6. Published wiki: static pages. (4.9)
7. Offline-first; cloud backup/sync deferred to V3 or V4. V1 has a manual local backup. (sections 1 and 6)
9. Family trees: everything (blood lines, marriages, adoptions, houses). (4.9.1) Birth and death dates stay free-text in V1; structured fantasy calendars remain a V1.5 item unless the client wants them sooner.

**Still open**
2. What does "map building" look like for the client today (uploaded images, hand-drawn, or generated)? Waiting on more information.
8. Which other Alhora-style world features does the client actually use (systems/rules, timelines and calendars, canvas boards, who-knows-what)? Waiting on the client and on more detail about Alhora.
10. Comments and tables in imported files: defaults chosen (comments dropped, simple tables kept). Confirm when testing real manuscripts.
