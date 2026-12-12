# Find and Replace (3.0.2)

Part of the 3.0.2 roadmap (entry ordering, graph portraits and pin undo, spelling suggestions [done], Find and Replace, whole family tree). Each is its own design.

## Intent and why
A writer needs to find a word or phrase in their manuscript and replace it, one match at a time or all at once: fixing a character's renamed name, a recurring typo, an overused word. Today the editor has no find at all (no Cmd/Ctrl+F), and the only search (`search_cmd`) covers entries and chapters across the world and replaces nothing.

## Goals
- **Find bar in the editor**, opened with Cmd/Ctrl+F (and a toolbar button), with a Find field, a Replace field, match count ("3 of 12"), Next / Previous, Replace, Replace all, and Close (Escape). All matches in the open chapter are highlighted; the current one is distinguished.
- **Scope control** (a dropdown or toggle in the bar): "This chapter" (default) or "Whole book" (the active book's chapters).
- **Options:** Match case (off by default), Whole word (off by default). Plain text only, no regular expressions.
- **This chapter:** replacing is an ordinary editor edit, so Ctrl/Cmd+Z undoes it, and autosave and normal revision snapshots apply.
- **Whole book:** the bar shows a per-chapter match count list; Replace all in this scope asks for confirmation ("Replace 14 matches in 6 chapters?"), then applies atomically. Before any chapter changes, a revision snapshot of its previous content is stored (reason `pre_replace`) so each chapter can be restored from History.
- Next / Previous in Whole book scope move through matches across chapters, opening the chapter that holds the match.

## Non-goals / anti-goals
- No regular expressions, no search in entries, glossary, titles, summaries or notes (chapter text only).
- No cross-book (whole world) replace.
- Replacing must never alter formatting, scene breaks, images, letters or text threads' structure, and must never produce a partially applied whole-book replace.
- Whole-book replace must never silently lose unsaved typing in the open chapter.

## Constraints
- Chapter text is TipTap/ProseMirror JSON stored per chapter (`chapters.content`); saving goes through `save_chapter_content` which recomputes plain text, word count and mentions (`rescan_chapter`).
- Works in the desktop app and in the browser (wasm) build: any new backend command must be registered for both (`lib.rs`, the wasm `dispatch` path, `src/lib/data/make.ts` and `adapter.ts`).
- Matches are found within a single text node's run (so a match never spans a formatting change, a paragraph boundary or a node boundary), and replacement text inherits the marks of the matched text. Matching text inside entry-mention highlights or `[[links]]`: replacing changes only the visible text; the link target is untouched.
- Accessible: the bar is a labelled region/search landmark with labelled fields, the match count is a polite live region, and every control is keyboard reachable.

## Approaches
1. **Matcher in the app, one new atomic save command (chosen).** One pure TypeScript matcher (`findMatches(doc, query, options)`) is the single source of truth for highlighting and replacing. This chapter: a ProseMirror plugin draws decorations and replaces with transactions (undo works). Whole book: the app computes the new documents and sends them to a new backend command that, in one database transaction, stores a `pre_replace` revision and saves every changed chapter. Atomic, snapshotted, and no matching logic in Rust.
2. **Matching and saving in Rust.** Atomic too, but the matching logic would exist twice (Rust for the book-wide replace, TypeScript for highlighting) and could disagree. Rejected.
3. **Sequential per-chapter saves with the existing save command.** Simplest, but not atomic and cannot force a snapshot (automatic revisions are rate-limited). Rejected: this is what the first sketch offered, and the new command removes its partial-failure risk.

The user picked approach 1 (the sketch with matching in the app); the one new backend command in it is the assistant's refinement, to make the whole-book replace atomic and snapshotted.

## Decided with the user
- Chapter scope by default, with a scope control for the whole book.
- Plain text, case-insensitive and whole-word-off by default, no regex.
- Matching stays inside single text runs; marks are preserved.

## Assistant's calls (open to correction)
- New command `replace_in_chapters_cmd(book_id, edits: [{ chapter_id, content }])`: one transaction; for each edit that changes content, insert a `pre_replace` revision of the previous content, then update content, plain text, word count and mentions as `save_chapter_content` does; reject chapters not in that book; return the new word counts. History shows the reason as "before find and replace".
- Whole-book replace first flushes the open chapter's pending autosave, then after the command reloads the open chapter's editor content from the database so the editor never holds stale text.
- Replace all in the open chapter in "This chapter" scope is a single undoable transaction.
- The find bar remembers nothing between sessions (no persisted state).
- Empty search text finds nothing; a replace of a match with the identical text is a no-op and not counted.

## Left to the builder
- Exact bar layout, wording and styling consistent with the existing toolbar.
- Match highlighting colours (via theme variables, with a non-colour cue for the current match).
- How Next / Previous across chapters navigates (select the chapter via the manuscript store, then scroll the match into view).
- Performance for a long book (matching is a pure in-memory pass over each chapter's JSON; chapters can be fetched with `getChapter` as needed).
