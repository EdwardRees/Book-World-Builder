# Spelling suggestions you can find (3.0.2)

Part of the 3.0.2 roadmap: entry ordering, graph portraits and pin undo, spelling suggestions, Find and Replace, whole family tree. Each is its own design; this one covers spelling only.

## Intent and why
Writers don't see suggestions for underlined words (reported on 3.0.0 and 3.0.1). The backend is fine: `spell_suggest_cmd` returns good suggestions and its Rust test passes. The problem is reaching them. `SpellMenu` opens only on right-click of an underlined word or Cmd/Ctrl+. , nothing says so, and clicking does nothing. The word under the cursor is also never underlined until the editor loses focus, so a word just mistyped has nothing to click.

## Goals
- Clicking an underlined word, or Cmd/Ctrl+., opens a popover under the word with the top suggestions as buttons, then "Add to glossary" and "Ignore for this session". Right-click opens the same popover.
- The word being typed is underlined after about a second without typing, without leaving the editor.
- A one-time hint at the first underline: "Click an underlined word for suggestions".

## Non-goals / anti-goals
- No new dictionary, language support or suggestion ranking.
- Autocorrect behaviour is unchanged. It must still never "correct" character names or glossary terms.
- The popover must not steal typing: Escape or typing elsewhere dismisses it and returns focus to the editor.

## Constraints
- Reuse `SpellMenu`, `data.spellSuggest` and the spellcheck extension (`src/lib/editor/extensions/spellcheck.ts`); change only how the menu opens and when the cursor word is flagged.
- Keyboard and screen-reader access as today (menu roles, arrow keys, Escape).
- Works in the browser build as well as desktop.

## Approaches
1. **Open the existing menu from click and keyboard, flag the cursor word after a pause (chosen).** Smallest change, reuses tested code.
2. A separate "Check spelling" side panel listing every misspelling. More discoverable overall, but a bigger feature; can come later.
3. Inline ghost-text suggestions as you type. Intrusive and a poor fit for names and invented words.

## Decided
Approach 1, with the three goals above, as agreed in conversation.

## Left to the builder
- Click versus text-selection handling (a click that places the caret in an underlined word should open the popover; drag-selecting should not).
- The pause length (about 1 s) and where the one-time hint is remembered (settings store).
- First step: reproduce in a real window whether right-click ever opens the menu, and fix any bug found there before the rest.
