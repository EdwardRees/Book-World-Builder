# Find and Replace Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Find / Replace bar in the chapter editor (Cmd/Ctrl+F) with a scope control: this chapter (default) or the whole book.

**Architecture:** One pure string matcher is the single source of truth. A ProseMirror extension uses it for highlights and in-chapter replace (ordinary undoable edits). Whole-book scan and replace run in the app over each chapter's stored JSON, and apply through one new atomic backend command that snapshots each chapter first.

**Tech Stack:** TipTap/ProseMirror, Svelte 5, vitest + jsdom, Rust (rusqlite) command table `wf_commands!`.

**Spec:** `docs/superpowers/specs/2026-12-12-find-and-replace-design.md`

## Global Constraints

- Plain text only, no regex. Options: match case (default off), whole word (default off).
- Matches stay inside ONE text node; they never span a mark change, paragraph or node boundary. Replacement text inherits the matched text node's marks.
- Searchable: every text node in any node (paragraphs, headings, quotes, lists, letters, text-thread sender and body). Not searched: inline atoms (`wikiLink`), so `[[link]]` labels are never changed.
- Whole word: the characters before and after a match must not be a Unicode letter, digit or combining mark (`/[\p{L}\p{N}\p{M}]/u`). Case-insensitive = compare `toLowerCase()` (locale independent). Replacement is inserted exactly as typed. Empty query finds nothing. A replacement identical to the matched text is a no-op and not counted.
- Revision snapshot reason is `manual` (the `chapter_revisions.reason` CHECK allows only `auto`, `manual`, `pre_import`, `pre_restore`); no migration.
- Backend command is `replace_in_chapters_cmd(db, book_id: String, edits: Vec<ReplaceEdit>)`, `ReplaceEdit { chapter_id: String, content: String, expected_updated_at: String }`, returns `Vec<ReplaceResult>` with `ReplaceResult { chapter_id: String, word_count: i64, updated_at: String }`. One transaction; the whole batch is rejected (`DbError::Invalid`) if any chapter is not in `book_id` or its `updated_at != expected_updated_at`, or content is not a TipTap `doc`. Declared once inside `wf_commands!` in `src-tauri/src/commands/mod.rs`, like `save_chapter_content_cmd`, and registered wherever that command is registered in `src-tauri/src/lib.rs`.
- Desktop and browser (wasm) builds both work: the command table generates the web dispatch, so no separate web registration, but `src/lib/data/make.ts` and `adapter.ts` need the new method.
- Accessibility: find bar is `role="search"` with a label, labelled fields, a polite live region for "3 of 12", every control keyboard reachable, Escape closes it and returns focus to the editor.
- Whole-book replace must flush the open chapter first (`manuscript.flush()`), make the editor read-only while the command runs, and reload the open chapter afterwards (`manuscript.version++` remounts the editor).

## Review Focus

- A search with an empty query, or only whitespace-sensitive text, finds nothing and replaces nothing.
- A query that matches text inside a letter, a text-thread message, or a heading is found and replaced; a `[[wikiLink]]` atom is never changed.
- Replacing keeps bold/italic marks of the matched text; a match split across two differently-marked text nodes is NOT found.
- A replacement that contains the query (replace "cat" with "concat"), or an empty replacement (delete matches), is applied exactly once per original match, never re-scanned, and never loops.
- Whole-book replace with a stale `updated_at` (chapter edited after the scan) changes nothing and reports why; a chapter from another book is rejected; nothing partial is written on any failure.
- Whole-word matching with apostrophes, accents and digits ("cat's", "café", "cat2").

---

### Task 1: The pure matcher

**Files:**
- Create: `src/lib/findReplace.ts`
- Test: `src/lib/findReplace.test.ts`

**Interfaces:**
- Produces:
  - `export interface FindOptions { caseSensitive: boolean; wholeWord: boolean }`
  - `export const DEFAULT_FIND_OPTIONS: FindOptions` (both false)
  - `export function findInString(text: string, query: string, opts: FindOptions): { from: number; to: number }[]` (non-overlapping, left to right, UTF-16 offsets into `text`; `[]` for an empty query)
  - `export function countInDoc(doc: TipTapNode, query: string, opts: FindOptions): number`
  - `export function replaceInDoc(doc: TipTapNode, query: string, replacement: string, opts: FindOptions): { doc: TipTapNode; count: number }` (returns a new tree; unchanged nodes may be shared; `count` excludes no-op replacements; walks every node with `type === 'text'`; marks and all other attrs preserved)
  (`TipTapNode` is exported from `$lib/types`.)

- [ ] **Step 1: Write the failing tests** (vitest, no DOM) pinning, with exact values:
  - `findInString('The cat sat on the Cat mat', 'cat', {caseSensitive:false,wholeWord:false})` returns two ranges `[{from:4,to:7},{from:20,to:23}]`; with `caseSensitive:true` only the first.
  - whole word: `'cat concatenate cat\'s cat2 café'` for `'cat'` with `wholeWord:true` finds `cat` (index 0) and `cat's`'s `cat` and not `concatenate` nor `cat2`; for `'caf'` finds nothing, for `'café'` finds one.
  - overlap: `findInString('aaa','aa',…)` is `[{from:0,to:2}]`.
  - empty query returns `[]`.
  - `countInDoc` counts across a doc with a heading, a `letter` containing a paragraph, and a `textThread > textMessage > textSender/textBody`, and ignores a `wikiLink` atom whose `attrs.label` contains the query.
  - `replaceInDoc` on a paragraph `[ {text:'The cat ', marks:[bold]}, {text:'cat'} ]`: replacing `cat`→`dog` gives `'The dog '` (bold kept) and `'dog'`, `count` 2; a match split over the two text nodes (`'ca'`+`'t'`) is not found.
  - replacement containing the query (`cat`→`concat`) applies once per original match; empty replacement deletes the matches and drops a text node that becomes empty.
  - replacement identical to the match (`cat`→`cat`, case-sensitive) counts 0.

- [ ] **Step 2: Run to confirm they fail**

Run: `pnpm vitest run src/lib/findReplace.test.ts`
Expected: FAIL (module missing).

- [ ] **Step 3: Implement** `src/lib/findReplace.ts` with the exact signatures above. Matching: lower-case both strings when `!caseSensitive` (the offsets are unchanged because only ASCII-safe case-insensitivity is promised; if `toLowerCase` changes the string length for some character, fall back to a case-insensitive scan by code point so offsets still refer to the original text). Whole word uses `/[\p{L}\p{N}\p{M}]/u` on the single code points before `from` and after `to`.

- [ ] **Step 4: Run to confirm they pass**

Run: `pnpm vitest run src/lib/findReplace.test.ts`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/lib/findReplace.ts src/lib/findReplace.test.ts
git commit -m "feat(find): pure find/replace matcher over text and TipTap JSON"
```

### Task 2: Atomic whole-book replace command

**Files:**
- Modify: `src-tauri/src/commands/chapters.rs` (new `replace_in_chapters`, `ReplaceEdit`, `ReplaceResult`)
- Modify: `src-tauri/src/commands/mod.rs` (declare `replace_in_chapters_cmd` inside `wf_commands!`, next to `save_chapter_content_cmd`), `src-tauri/src/lib.rs` (add to the handler list next to `save_chapter_content_cmd`)
- Modify: `src/lib/data/adapter.ts`, `src/lib/data/make.ts`, `src/lib/types.ts` (`ReplaceEdit`, `ReplaceResult`)
- Test: tests in `chapters.rs` (`mod tests`) and a dispatch test beside the others in `src-tauri/src/dispatch.rs` or `web_files.rs` pattern

**Interfaces:**
- Consumes: existing `insert_revision`, `extract_plain_text`, `count_words`, `crate::mentions::rescan_chapter`, `now()`.
- Produces: Rust `pub fn replace_in_chapters(conn: &Connection, book_id: &str, edits: &[ReplaceEdit]) -> DbResult<Vec<ReplaceResult>>`; TS `data.replaceInChapters(bookId: string, edits: ReplaceEdit[]): Promise<ReplaceResult[]>` with `ReplaceEdit { chapter_id: string; content: string; expected_updated_at: string }` and `ReplaceResult { chapter_id: string; word_count: number; updated_at: string }`.

- [ ] **Step 1: Write the failing Rust tests** (`cargo test --manifest-path src-tauri/Cargo.toml replace_in_chapters`), using the file's `setup()` and `doc()` helpers:
  - `replaces_content_in_one_transaction_and_snapshots`: two chapters with content, one edit each; afterwards both contents changed, `list_revisions` of each contains one revision with reason `manual` whose content is the OLD content, `updated_at` returned equals the stored one.
  - `rejects_the_whole_batch_on_a_stale_updated_at`: edit 1 valid, edit 2 with a wrong `expected_updated_at`: returns `Err(DbError::Invalid(_))`, and chapter 1's content and revisions are unchanged.
  - `rejects_a_chapter_of_another_book` (create a second book via the existing book-creation helper in tests): `Err`, nothing changed.
  - `rejects_content_that_is_not_a_doc` and `an_edit_with_identical_content_creates_no_revision`.
  - word count and plain text are recomputed (`SELECT word_count, plain_text`), and `rescan_chapter` ran (a mention of an entry in the new text appears in the mentions table, using the pattern of the existing save test).

- [ ] **Step 2: Run to confirm they fail**

Run: `cargo test --manifest-path src-tauri/Cargo.toml replace_in_chapters`
Expected: FAIL (function missing).

- [ ] **Step 3: Implement** `replace_in_chapters` in `chapters.rs`: one `unchecked_transaction`; for each edit load `(book_id, content, word_count, updated_at)` of the chapter, error on missing/foreign/stale; parse `content` and require `type == "doc"`; skip (no revision, no update) when it equals the stored content; else `insert_revision(&tx, id, &prev_content, prev_words, "manual")`, then `UPDATE chapters SET content, plain_text, word_count, updated_at` and `rescan_chapter`; commit once. Add the `_cmd` wrapper in `mod.rs` and the handler registration in `lib.rs` as the neighbours do; add the TS types, adapter method and `make.ts` line `replaceInChapters: (bookId, edits) => invoke('replace_in_chapters_cmd', { bookId, edits })`.

- [ ] **Step 4: Add the dispatch test** (pattern in `dispatch.rs` / `web_files.rs` tests: call `dispatch(ctx, "replace_in_chapters_cmd", &json!({ "bookId": ..., "edits": [...] }))` with camelCase edit keys inside edits as `chapter_id`/`expected_updated_at` snake_case as serialised by serde) and run the full Rust suite.

Run: `cargo test --manifest-path src-tauri/Cargo.toml && pnpm check`
Expected: all PASS, 0 errors.

- [ ] **Step 5: Commit**

```bash
git add src-tauri src/lib/data src/lib/types.ts
git commit -m "feat(find): atomic replace_in_chapters command with revision snapshots"
```

### Task 3: In-chapter find and replace extension

**Files:**
- Create: `src/lib/editor/extensions/findReplace.ts`
- Test: `src/lib/editor/findReplace.test.ts`

**Interfaces:**
- Consumes: `findInString`, `FindOptions` from Task 1.
- Produces: `export const FindReplace` (a TipTap `Extension`) whose `editor.storage.findReplace` holds `{ api: FindApi | null }`, with
  `export interface FindState { query: string; replacement: string; options: FindOptions; matches: { from: number; to: number }[]; current: number }` and
  `export interface FindApi { set(view, patch: Partial<Pick<FindState,'query'|'replacement'|'options'>>): void; state(view): FindState; next(view): void; prev(view): void; replaceCurrent(view): void; replaceAll(view): number; clear(view): void }`. Decorations: class `find-match` on every match and `find-current` on the current one (inline). `next/prev` wrap around and set the editor selection to the current match and scroll it into view. `replaceCurrent` replaces the current match and moves to the next one at the same position; `replaceAll` is ONE transaction (so one undo step) and returns the replaced count.

- [ ] **Step 1: Write the failing tests** (jsdom editor with StarterKit as in `spellcheck.test.ts`): matches in a two-paragraph doc with the exact positions; case/whole-word options change the match set; next/prev wrap and update `current`; `replaceCurrent` keeps bold marks and shifts later matches correctly; `replaceAll` returns the count, is undone by a single `editor.commands.undo()`, and does not loop when the replacement contains the query; decorations never appear in `editor.getHTML()`/JSON; an empty query clears all decorations; a doc change (typing) recomputes matches; `clear` removes decorations.

- [ ] **Step 2: Run to confirm they fail**

Run: `pnpm vitest run src/lib/editor/findReplace.test.ts`
Expected: FAIL.

- [ ] **Step 3: Implement** the plugin: state `{ query, replacement, options, matches, current, decos }` in a `PluginKey`; recompute `matches` on every doc change and on `set`, by walking `doc.descendants` and for each `node.isText` running `findInString(node.text, …)` and offsetting by `pos`. Replacement uses `tr.replaceWith(from, to, schema.text(replacement, node.marks))` (or `tr.delete` for an empty replacement) applied from the LAST match to the first so positions stay valid.

- [ ] **Step 4: Run to confirm they pass**

Run: `pnpm vitest run src/lib/editor/findReplace.test.ts && pnpm check`
Expected: PASS, 0 errors.

- [ ] **Step 5: Commit**

```bash
git add src/lib/editor/extensions/findReplace.ts src/lib/editor/findReplace.test.ts
git commit -m "feat(find): ProseMirror find/replace extension with highlights and undoable replace"
```

### Task 4: Whole-book scan and replace logic

**Files:**
- Create: `src/lib/findBook.ts`
- Modify: `src/lib/stores/manuscript.svelte.ts` (add `async reloadAfterReplace()`)
- Test: `src/lib/findBook.test.ts`

**Interfaces:**
- Consumes: Task 1 (`countInDoc`, `replaceInDoc`), Task 2 (`data.replaceInChapters`), `data.getChapter`, `data.listChapters`.
- Produces:
  - `export interface BookScan { chapters: { id: string; title: string; label: string; count: number; updated_at: string; content: string }[]; total: number }`
  - `export async function scanBook(bookId: string, ids: string[], query: string, opts: FindOptions): Promise<BookScan>` (fetches each chapter with `data.getChapter` in order; `content` is the stored JSON string)
  - `export async function replaceInBook(bookId: string, scan: BookScan, query: string, replacement: string, opts: FindOptions): Promise<{ replaced: number; chapters: number }>` (builds one edit per chapter with matches via `replaceInDoc` on `JSON.parse(content)`, `expected_updated_at: updated_at`; calls `data.replaceInChapters`; a rejection propagates as an `Error` with the backend message)
  - `manuscript.reloadAfterReplace(): Promise<void>`: relists the book's chapters (`data.listChapters`) into `this.chapters` and re-opens the current chapter from the database (`data.getChapter`, then `#show`, which bumps `version` so the editor remounts).

- [ ] **Step 1: Write the failing tests** (mock `$lib/data` the way `manuscript.test.ts` does): `scanBook` returns per-chapter counts and the total, and zero-match chapters have `count: 0`; `replaceInBook` sends edits only for chapters with matches, with `expected_updated_at` from the scan and content equal to `JSON.stringify(replaceInDoc(...).doc)`; it returns the counts; when `data.replaceInChapters` rejects, `replaceInBook` rejects with the message and nothing else is called; an empty query yields a scan with total 0 and no data calls beyond the fetches; `reloadAfterReplace` bumps `version` and updates chapter word counts.

- [ ] **Step 2: Run to confirm they fail**

Run: `pnpm vitest run src/lib/findBook.test.ts`
Expected: FAIL.

- [ ] **Step 3: Implement** `findBook.ts` and `reloadAfterReplace`.

- [ ] **Step 4: Run to confirm they pass**

Run: `pnpm vitest run src/lib/findBook.test.ts src/lib/stores/manuscript.test.ts && pnpm check`
Expected: PASS, 0 errors.

- [ ] **Step 5: Commit**

```bash
git add src/lib/findBook.ts src/lib/findBook.test.ts src/lib/stores/manuscript.svelte.ts
git commit -m "feat(find): whole-book scan and atomic replace orchestration"
```

### Task 5: The Find bar, wiring, docs

**Files:**
- Create: `src/lib/components/FindBar.svelte`
- Modify: `src/lib/components/Editor.svelte` (prop `find?: boolean`, register `FindReplace`, toolbar "Find" button, Cmd/Ctrl+F opens the bar, render `<FindBar>` under the toolbar), `src/routes/write/+page.svelte` (pass `find`)
- Modify: `CHANGELOG.md` (under `## 3.0.2`), `README.md` only if it lists editor features
- Test: `src/lib/components/FindBar.test.ts`

**Interfaces:**
- Consumes: Task 3 `FindApi` via `editor.storage.findReplace.api`; Task 4 `scanBook`, `replaceInBook`, `manuscript.reloadAfterReplace`; `manuscript.flush()`, `manuscript.chapters`, `manuscript.book`, `manuscript.open(id)`.
- Produces: `FindBar` props `{ editor: Editor | undefined; onclose: () => void }`.

- [ ] **Step 1: Write the failing component tests** (render `FindBar` with a real jsdom TipTap editor): typing in Find shows "n of m" in the live region and "No matches" for none; Next/Previous buttons and Enter / Shift+Enter move the current match; Replace and Replace all change the document and the count; the scope select defaults to "This chapter"; switching to "Whole book" (with `scanBook` mocked) lists each chapter with its count; "Replace all" in Whole book asks for confirmation text "Replace N matches in M chapters?" and only then calls `replaceInBook`, then `manuscript.reloadAfterReplace`; a rejected replace shows the error in a `role="alert"` and changes nothing; Escape calls `onclose`; the search region has `role="search"` and labelled inputs.

- [ ] **Step 2: Run to confirm they fail**

Run: `pnpm vitest run src/lib/components/FindBar.test.ts`
Expected: FAIL.

- [ ] **Step 3: Implement** `FindBar.svelte` (Find and Replace inputs, Match case and Whole word checkboxes, scope `<select>` with "This chapter" / "Whole book", Next, Previous, Replace, Replace all, Close; match count in a `role="status"` `aria-live="polite"` element). Whole book: before scanning call `await manuscript.flush()`, scan on query / option / scope change (debounced ~250 ms), show the per-chapter list (title and count, only chapters with matches), Next/Previous across chapters call `manuscript.open(chapterId)` first when the match lives in another chapter (then the editor remounts and the bar re-attaches; keep the bar's query state in a small module-level `$state` so it survives the remount), single Replace works only in the open chapter. Replace all in Whole book: confirm with an inline "Replace N matches in M chapters? / Replace / Cancel" row, set the editor non-editable (`editor.setEditable(false)`) while running, call `replaceInBook` then `manuscript.reloadAfterReplace()`, show "Replaced N matches in M chapters. Each chapter's earlier text is in History." in the status region. In `Editor.svelte`: register `FindReplace`, render the bar when open, `Mod-f` (only when the `find` prop is true) opens it and focuses the Find field, `find-match` / `find-current` styles use theme variables with an underline plus background so the current match is not colour-only.

- [ ] **Step 4: Run the full checks**

Run: `pnpm check && pnpm test && cargo test --manifest-path src-tauri/Cargo.toml`
Expected: all pass.

- [ ] **Step 5: CHANGELOG** under `## 3.0.2`: a paragraph on Find and Replace (Cmd/Ctrl+F, this chapter / whole book, match case and whole word, plain text, whole-book replace is all-or-nothing with each chapter's earlier text kept in History, `[[wiki link]]` labels are not changed), ending "Checked by automated tests only, not yet in a real window." (the controller edits this sentence after a hand check).

- [ ] **Step 6: Commit**

```bash
git add -A
git commit -m "feat(find): Find and Replace bar with chapter and whole-book scope"
```
