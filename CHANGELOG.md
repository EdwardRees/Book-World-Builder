# Changelog

## Unreleased

Imports from DOCX and ODT now keep each paragraph's first-line indent, left/right indent, spacing before and after,
line height and alignment, and the most common values become the default of a book with no chapters yet. An import
into a book that already has chapters keeps that book's default and stores each imported paragraph's layout against
it, so nothing already written changes. New paragraphs match the one you press Enter in. A "Paragraph" control in the editor toolbar sets these per paragraph. DOCX, ODT, EPUB and print
export write them back out.

## 3.0.0

WorldForge is now InkAlly. The bundle identifier is now `com.inkally.app`, so the app data folder is new and
starts empty. The database file and backups are named `inkally.db` / `inkally`. A temporary "Bring over your
WorldForge book" button on the backup page (desktop and browser) finds the old book, shows what it holds and
replaces the current book with it, after a safety backup. The old data is only read. WorldForge backup zips are
not accepted by InkAlly's restore. Nothing else changes in the editor.

## 2.0.0

First release. Manuscript editor with a linked world-building database (entries, mentions, wiki, maps,
relationship graph, family tree, timeline and calendars, boards, story lens), import from DOCX and ODT, export to
DOCX, ODT, EPUB, print / PDF and a spoiler-aware static wiki, book styles, covers, spell-check, themes with a
built-in editor, and local backups. See README.md for the full list and the known gaps.
