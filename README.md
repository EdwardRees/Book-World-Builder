# WorldForge (working name)

A desktop app for authors that combines a manuscript editor with a linked world-building database. Your characters, places, and lore live next to the chapters that mention them, and the app keeps the two connected: aliases are understood, mentions are indexed, and search finds a character by any of their names.

It is a local-first replacement for Alhora. Nothing leaves your machine.

The product spec is in [IDEA.md](IDEA.md). Original notes are in [Original.md](Original.md).

## Status

V1 is built (all 17 steps of the IDEA.md build order). It has automated test coverage, but it has not yet had a full manual pass in the real app. See [Known gaps](#known-gaps).

## Features

- **Writing**: chapter editor with outline, word counts, autosave, revision history, and block moving (drag handle or Alt+↑/↓), and custom blocks: letters (Ctrl/Cmd+Alt+L) and text threads (Ctrl/Cmd+Alt+T; Enter adds a message, Ctrl/Cmd+Alt+S switches side, Ctrl/Cmd+Alt+Backspace removes one). They export to DOCX as styled, indented paragraphs. Tab indents; Esc then Tab leaves the editor.
- **Spell-check and autocorrect**: bundled Hunspell-compatible dictionary. Names and glossary terms are never "corrected".
- **Import and export**: DOCX and ODT import with chapter detection and a review screen. DOCX export.
- **World entries**: aliases, templates (including a System / Rule template with structured Costs, Limits and Exceptions lists), tags, chapter breakdowns, relationships, memberships, and a mention index with highlights in the reading view.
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
- **Story order** is (book series order, chapter position). "As of chapter N" queries use inclusive bounds where NULL means open.

## Conventions

- Every mouse action has a keyboard or form alternative. Graph, family tree, and atlas have list or table alternatives.
- File paths from the UI are untrusted: the asset store is confined to `assets/<name>`, and restore validates the zip, schema version, and integrity before replacing anything (and takes a pre-restore backup first).
- Theme values are whitelisted so a theme file cannot inject CSS. FTS user input is quoted.

## Project layout

```
src/routes/        pages: write, read, import, world, wiki, graph, atlas, family,
                   glossary, progress, audit, export, backup
src/lib/data/      adapter + Tauri implementation
src/lib/editor/    TipTap extensions
src/lib/wiki/      pure wiki components
src/lib/templates/ built-in entry templates (JSON)
src/lib/themes/    theme loading and validation
src-tauri/src/     Rust: db, commands, mentions, import, export, spell, audit, backup
```

## Known gaps

- Not yet clicked through in the real app: entry editing, audit page, family and relationship forms, native file dialogs, mouse dragging of blocks and map items, restore with window reload, PNG export.
- DOCX export is verified in LibreOffice only, not Microsoft Word or Google Docs.
- Import does not bring over footnotes, images, or comments. Tables become plain paragraphs. Chapter detection rules are untuned on real manuscripts.
- Re-importing an exported DOCX loses some formatting (numbered lists become bullets, scene-break styles reset).
- Maps are the minimal useful version.

## Licenses

MIT. Third-party notices, including the bundled spell-check dictionary, are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
