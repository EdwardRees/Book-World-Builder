# Spelling suggestions you can find Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make spelling suggestions reachable: click an underlined word (or Cmd/Ctrl+.) opens the suggestion popover, the word being typed is underlined after a ~1 s pause, and a one-time hint explains it.

**Architecture:** All behaviour lives in the ProseMirror spellcheck plugin (`createSpellPlugin`); `Editor.svelte` only wires callbacks. The existing `SpellMenu` popover and `data.spellSuggest` are reused unchanged.

**Tech Stack:** TipTap/ProseMirror, Svelte 5, vitest + jsdom (fake timers).

**Spec:** `docs/superpowers/specs/2026-12-12-spelling-suggestions-design.md`

## Global Constraints

- Reuse `SpellMenu`, `data.spellSuggest` and `src/lib/editor/extensions/spellcheck.ts`; change only how the menu opens and when the cursor word is flagged.
- Autocorrect is not touched.
- The popover must not steal typing: Escape or a click elsewhere dismisses it and (for Escape) returns focus to the editor (already how `SpellMenu` behaves).
- Works in the browser build and desktop; no Rust changes.
- Pause length is about 1 second.

## Review Focus

- A click that only places the caret in an unflagged word does nothing (no menu).
- A drag-select, or a click with Shift/Ctrl/Cmd/Alt held, does not open the menu.
- A word the user just ignored or added to the glossary is not clickable (no decoration, no menu).
- Cmd/Ctrl+. on a word being typed (inside the pause) still opens the menu if the word is misspelled.
- Spell-check off, or no dictionary for the language: no underline, no click menu, no hint.

---

### Task 1: Flag the word being typed after a pause

**Files:**
- Modify: `src/lib/editor/extensions/spellcheck.ts` (`build`, `wordAtCursor`, the plugin `view.update`)
- Test: `src/lib/editor/spellcheck.test.ts`

**Interfaces:**
- Produces: `export const TYPING_PAUSE_MS = 1000` in `spellcheck.ts`.

- [ ] **Step 1: Write the failing tests** (in `spellcheck.test.ts`, inside `describe('spell-check plugin')`, using fake timers and `check` flagging `'wrold'`):
  - `'does not flag the word being typed, then flags it after TYPING_PAUSE_MS'`: build the editor with content `The wrold`, focus-free; `editor.commands.setTextSelection(editor.state.doc.content.size - 1)` (caret at end of `wrold`); `editor.commands.insertContent('x')` then delete it with `deleteRange` so the doc changes with the caret still inside `wrold`; advance 500 ms: expect decorations length 0; advance to `TYPING_PAUSE_MS + 500` total: expect length 1.
  - `'flags the word under the caret straight away when the caret merely moves into it'`: no edit, `setTextSelection` into `wrold`, advance 500 ms: expect length 1.
  - `'Mod-. finds a misspelled word under the caret even inside the pause'`: after the edit in the first test and before the pause ends, call `editor.view.someProp('handleKeyDown', f => f(editor.view, new KeyboardEvent('keydown', { key: '.', metaKey: true })))`; expect `onMenu` to have been called once with `word: 'wrold'`.

- [ ] **Step 2: Run to confirm they fail**

Run: `pnpm vitest run src/lib/editor/spellcheck.test.ts`
Expected: the three new tests FAIL (the first two because the cursor word is skipped or `TYPING_PAUSE_MS` is missing, the third because `wordAtCursor` only reads decorations).

- [ ] **Step 3: Implement** in `spellcheck.ts`:
  - Add `export const TYPING_PAUSE_MS = 1000;` and a `let lastEdit = 0` in `createSpellPlugin`.
  - In the plugin `view.update`, when `prev.doc !== v.state.doc` set `lastEdit = Date.now()` and `schedule(v, TYPING_PAUSE_MS + 50)` in addition to the usual `schedule(v)` (the later call replaces the earlier timer, so schedule once at `TYPING_PAUSE_MS + 50` only when the caret sits inside a cached-misspelled word; otherwise keep the normal delay).
  - In `build`, replace the `selection.empty && view.hasFocus() && ...` test with the same range test gated on `Date.now() - lastEdit < TYPING_PAUSE_MS` (no `hasFocus`).
  - `wordAtCursor`: find the word from `docWords(doc)` containing `selection.from`, and return it if `cache.get(word) && !ignored.has(word.toLowerCase())`, instead of reading decorations.

- [ ] **Step 4: Run to confirm they pass**

Run: `pnpm vitest run src/lib/editor/spellcheck.test.ts`
Expected: all PASS, including the existing tests.

- [ ] **Step 5: Commit**

```bash
git add src/lib/editor/extensions/spellcheck.ts src/lib/editor/spellcheck.test.ts
git commit -m "feat(spell): flag the word being typed after a pause; Mod-. works inside it"
```

### Task 2: Click an underlined word to open suggestions

**Files:**
- Modify: `src/lib/editor/extensions/spellcheck.ts` (`props.handleClick`)
- Test: `src/lib/editor/spellcheck.test.ts`

**Interfaces:**
- Consumes: `SpellOptions.onMenu(info: SpellMenuInfo)` (existing).

- [ ] **Step 1: Write the failing tests**, calling `editor.view.someProp('handleClick', f => f(editor.view, pos, event))` with `event = new MouseEvent('click', { clientX: 10, clientY: 20, ... })`:
  - `'a plain click on an underlined word opens the menu with its range and the click coordinates'`: expect `onMenu` called with `{ word: 'wrold', from, to, x: 10, y: 20 }` and `someProp` result `true`.
  - `'a click on a correct word, an ignored word, or outside any word does nothing'`: expect `onMenu` not called and result falsy.
  - `'clicks with Shift, Ctrl, Alt or Meta held do not open the menu'`.
  - `'a non-empty selection does not open the menu'`: set a range selection over the word first, then click; expect not called.

- [ ] **Step 2: Run to confirm they fail**

Run: `pnpm vitest run src/lib/editor/spellcheck.test.ts`
Expected: FAIL (no `handleClick` prop).

- [ ] **Step 3: Implement `handleClick(view, pos, event)`** in the plugin `props`: return `false` when a modifier key is down or `!view.state.selection.empty`; find the decoration at `pos` as `contextmenu` does; if found, call `opts.onMenu({ from, to, word, x: event.clientX, y: event.clientY })` and return `false` (do not swallow the click, so the caret still lands in the word). ProseMirror only calls `handleClick` for a click without a drag, so drag-select is excluded.

- [ ] **Step 4: Run to confirm they pass**

Run: `pnpm vitest run src/lib/editor/spellcheck.test.ts && pnpm check`
Expected: PASS, no type errors.

- [ ] **Step 5: Commit**

```bash
git add src/lib/editor/extensions/spellcheck.ts src/lib/editor/spellcheck.test.ts
git commit -m "feat(spell): click an underlined word to open its suggestions"
```

### Task 3: One-time hint, docs and a real-window check

**Files:**
- Modify: `src/lib/editor/extensions/spellcheck.ts` (option `onFirstFlag?: () => void`)
- Modify: `src/lib/stores/settings.svelte.ts` (`spellHintSeen`, `markSpellHintSeen()`)
- Modify: `src/lib/components/Editor.svelte` (wire the hint, update the static hint text)
- Modify: `CHANGELOG.md`, `README.md` (spell-check line, if it describes the right-click menu)
- Test: `src/lib/editor/spellcheck.test.ts`

**Interfaces:**
- Consumes: Task 1 and 2 behaviour.
- Produces: `SpellOptions.onFirstFlag?: () => void` (called at most once per editor, the first time any decoration is built); `settings.spellHintSeen: boolean` and `settings.markSpellHintSeen(): Promise<void>` (stores `'spell_hint_seen'` = `'true'`; `load()` reads it).

- [ ] **Step 1: Write the failing test** `'onFirstFlag fires once, the first time a word is underlined, and not when nothing is misspelled'`: two editors/phases with fake timers; with no misspellings advance 500 ms and expect 0 calls; after content with `wrold` expect exactly 1 call, and still 1 after further edits.

- [ ] **Step 2: Run to confirm it fails**

Run: `pnpm vitest run src/lib/editor/spellcheck.test.ts`
Expected: FAIL.

- [ ] **Step 3: Implement.**
  - Extension: a `firstFlagged` boolean in `createSpellPlugin`; in `run`, when `decos.find().length > 0` and not yet fired, set it and call `opts.onFirstFlag?.()`.
  - Settings: add `spellHintSeen = $state(false)`, read `all.spell_hint_seen === 'true'` in `load()`, and `markSpellHintSeen()` that sets it and calls `data.setSetting('spell_hint_seen', 'true')`.
  - `Editor.svelte`: pass `onFirstFlag: () => { if (!settings.spellHintSeen) { spellHint = true; void settings.markSpellHintSeen(); } }`; render `{#if spellHint}<span class="hint" role="status">Click an underlined word for spelling suggestions</span>{/if}` beside the existing hint, cleared by a 10 s timeout and on first menu open; change the static hint text `Ctrl/Cmd+. for spelling` to `click a word or Ctrl/Cmd+. for spelling`.
  - `CHANGELOG.md`: a `## 3.0.2` section (above 3.0.1) with a paragraph on the new behaviour, ending "Checked by automated tests only, not yet in a real window." until step 5 is done.

- [ ] **Step 4: Run the full checks**

Run: `pnpm check && pnpm test`
Expected: all pass.

- [ ] **Step 5: Try it in a real window** (`pnpm tauri dev`, or `pnpm build:web && pnpm serve:web`): type `wrold`, pause about a second, see the underline appear; click it and see suggestions including `world`; pick one; right-click and Cmd/Ctrl+. open the same popover; the hint shows once and not after a reload. If right-click or click shows "No suggestions" or nothing opens, stop and debug that first (systematic-debugging) and record what was found. Update the CHANGELOG sentence to say what was checked by hand.

- [ ] **Step 6: Commit**

```bash
git add -A
git commit -m "feat(spell): one-time hint, changelog and docs for clickable suggestions"
```
