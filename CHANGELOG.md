# Changelog

## 3.0.4

Entries on the World page can be gathered into groups of your own, for example the members of a family. Use "New group" beside a type's heading, name it, then put entries in by dragging them onto the group's header (or onto another entry in it), or by using the "Move to group" menu that appears beside an entry when you hover or tab to it. Groups can be renamed, moved up or down, collapsed (the choice is remembered), and deleted; deleting a group asks first and keeps its entries, which become ungrouped. Alt+Up and Alt+Down still reorder an entry, within its group. "Sort A–Z" sorts inside each group. Searching shows the matches under their group, and dragging is off while you filter or search, as before. An entry is in one group at a time, and changing an entry's type takes it out of its group. Existing books look the same until you make a group. Checked by automated tests and by hand in the browser build (Chromium): creating a group, moving entries in by the menu and by dragging, collapsing, and the result after a reload. Not yet tried in the desktop app window or on macOS.

The desktop window no longer intercepts drags, which should make dragging entries (and the outline) work in the app as it does in the browser; not yet confirmed in the desktop app. The menu now lists Book first (Book, Write, World, Publish, System). Blank space no longer appears below the page when you scroll the entry editor, and the Read page's Fit zoom measures the real scrollbar instead of assuming 17 pixels.

## 3.0.3

Siblings are now recorded by hand instead of being worked out from shared parents. In a character's Family section, a new "Siblings" list shows each recorded sibling with its kind (Full sibling, Half-sibling or Step-sibling, changeable from the list) and a Remove button, and "Add sibling" links another character with the kind you choose. Existing books keep their siblings: when a book is opened, the siblings it used to work out are converted to stored links. Step-siblings are now recorded both ways, so someone who used to show a step-sibling only from one side now shows it from both. This lets you record a sibling without inventing the parents they share, for example a parent's brother or sister (the character's aunt or uncle) without adding a grandparent. "Suggest from shared parents" lists people who share a parent with the character and are not yet linked, and adds only the ones you tick. Whole family follows a hand-entered sibling (and their children) only when that sibling has no recorded parents; a sibling with parents is reached through them as before. The Family tree draws sibling links as connectors between the cards (siblings who share a parent in the tree look as before, joined through that parent; the others get a connector: solid for full, dashed for half, dotted for step), and its list view and screen-reader summary now include siblings (the summary mentions sibling links only when there are some). Checked by automated tests only: the new Rust tests, the front-end tests and the type check; the editor section and the tree were not yet looked at in a running app, and a database made before this change was not opened to confirm its siblings carry over. Not yet tried in the desktop app window or on macOS.

The Connections graph and the Family tree open and move more smoothly, especially on slower computers. Portraits are now drawn from small copies made once per session, instead of the full-size photo (which could be several megabytes) being decoded and redrawn on every frame; the original image is not changed. Portraits fill in a moment after the shapes appear, so the graph is usable straight away. Dragging an entry now moves only that entry while you hold it, and its neighbours make room briefly after you drop it (they used to be re-laid-out continuously). Connection labels are only drawn while an entry or connection is hovered, focused or selected. Checked by automated tests, and the image shrinking by hand in the browser build (Chromium); not timed on a slow machine, and not yet tried in the desktop app window or on macOS.

## 3.0.2

Spelling suggestions are easier to reach. Click an underlined word to open its suggestions (the caret still lands in the word, and a click does not move your keyboard focus: keep typing and the menu closes, or press the Down arrow to move into it); right-click and Ctrl/Cmd+. open the same popover. A word you are still typing is no longer left unflagged: it is underlined about a second after you stop typing, and Ctrl/Cmd+. works inside it. The first time a word is underlined, a short note says "Click an underlined word for spelling suggestions"; it goes away after ten seconds or when you open the menu, and is not shown again. Checked by automated tests and by hand in the browser build (Chromium): click, right-click, Ctrl+., typing after a click and picking a suggestion with Enter. Not yet tried in the desktop app window or on macOS.

Find and Replace in the chapter editor. Press Ctrl/Cmd+F (or the toolbar's Find button) to open a bar under the toolbar; selected text, if it is one short line, fills the Find field. Matches are highlighted in the text (the current one is also underlined), "3 of 12" or "No matches" is announced, and Enter / Shift+Enter or the Next and Previous buttons move between them. "Match case" and "Whole word" narrow the search. The search is plain text, not a pattern. "Replace" changes the current match and "Replace all" every match in the open chapter; both can be undone with Ctrl/Cmd+Z. Set "Search in" to "Whole book" to see every chapter that has matches with its count (click one to open it; Next and Previous carry on into the next chapter), and "Replace all" there asks "Replace N matches in M chapters?" first. A whole-book replace is all-or-nothing: if any chapter cannot be changed (for example it was edited elsewhere after the search), nothing is changed, and each changed chapter's earlier text is kept in its History. `[[wiki link]]` labels are not changed. Esc closes the bar and returns to the text. Notes and entry editors keep the browser's own find. Checked by automated tests and by hand in the browser build (Chromium): finding in a chapter, a whole-book replace with a match in the open chapter, the saved result after a reload, and restoring the earlier text from History. Not yet tried in the desktop app window or on macOS.

Entries on the World page can be put in your own order. Drag an entry onto another in the same type group, or focus it and press Alt+Up / Alt+Down (focus stays on the entry and the move is announced). Each type keeps its own order; a "Sort A–Z" button on an ordered group puts it back to alphabetical. New entries go to the end of an ordered group. Dragging is switched off while you filter by type or search, with a note saying to clear them first. Other lists stay alphabetical. The order is stored in the world, so it travels with backups. Checked by automated tests and by hand in the browser build (Chromium): dragging, Alt+Up, the order after a reload, and Sort A–Z. Not yet tried in the desktop app window or on macOS.

Connections graph: an entry with a portrait now shows it on its node, inside the usual type-coloured outline (entries without a portrait look as before; a portrait that cannot be loaded leaves the plain shape). After "Release pins", an "Undo release" button (or Ctrl/Cmd+Z) puts your pinned positions back and saves them; the undo is dropped as soon as you move another entry or change world. Keyboard focus moves to the Undo button after a release, and the announcement says how to undo. Checked by automated tests and by hand in the browser build (Chromium): a portrait on a node, Release then Undo from the keyboard, and the restored pins after a reload. Not yet tried in the desktop app window or on macOS (including that Cmd+Z reaches the page there).

Family tree: a new "Whole family" checkbox (off by default, next to "Include spouses’ families") shows the whole family around the chosen character, not only parents, children and partners. For every ancestor shown it also draws all of that ancestor's descendants, so siblings, aunts and uncles, cousins, nieces and nephews appear, with their partners and the other parent of each child; all link kinds count (adoptive, step, foster) and the generation settings still apply (ancestors 2 reaches the grandparents' whole line). A very large family stops at about 150 people, keeping those closest to the chosen character, and the summary line and exports say "Showing the nearest N of M people". Nothing changes for trees without the option. Checked by automated tests and by hand in the browser build (Chromium): turning the option on added the uncle and cousin to a small family. Not yet tried in the desktop app window or on macOS, or with a very large family.

## 3.0.1

Scene-break image ornaments can now be resized. Select a break and drag the handle at its bottom-right corner, or type a percent of the text width (10 to 100) in its "Size (% of text width)" field; "Use default size" returns the break to the book default. The handle also works from the keyboard as a slider: arrow keys change the size by 1, Shift with an arrow key by 10, and Home and End jump to 10 and 100. The book's own default size is the "Default size (%)" field beside "Choose default image…" (shown when the book default is an image), and "Standard size" clears it. A size keeps the picture's proportions, and a very tall picture is capped in height (the picture shrinks to fit and the handle stays on its edge). The cap is a third of the window height in the editor and in the non-paged Read view, a third of the real page text height only in the paged Read view, a third of the maximum image height in Word and ODT, and a third of the viewport height in EPUB and print (an EPUB has no fixed text height, so EPUB falls back to an em-based cap in readers without `vh`). It applies in the editor, the Read page, print, Word, ODT and EPUB. A book with no size set looks exactly as before, imported ornaments start at the standard size, and ordinary image blocks do not resize. Checked by automated tests only: the Word, ODT and EPUB files were not opened in Word, an ODT editor or an EPUB reader, the EPUB and print height cap uses the viewport height, not a page text height, and has not been seen in real readers, and the drag has not been tried in a real window.

Several small fixes. On the Chapters page a failed save now shows its alert only on the card that failed, not on another card; an edit that could not be saved before you left the page is kept and offered back, with a message, when you return to that book's chapters; keyboard focus moves to the next card, the previous one or the filter bar when an edit removes a card from a filtered view; and switching books clears the old book's chapter cards at once. On Home, the page now waits for the book to finish loading before choosing between Manage and the shelf, a book that never loads leaves you the Manage view instead of a dead end, and picking Manage after the shelf's "+" saves it as your launch view. In the Connections graph, entries added by the slider or filters appear near their neighbours rather than stacked in the corner, and an entry with keyboard focus keeps its labels while the mouse hovers another. Checked by automated tests only.

Reset to defaults on the Book style page now puts the page layout back but keeps the book's paragraph formatting (the indents and spacing taken from an import), so new paragraphs still match your document; the confirmation says so. Checked by automated tests only.

The Connections graph is tidier and easier to read. Entries are spaced so their names fit, the canvas grows for bigger
worlds, and the layout is chosen from a few starting arrangements (fewer for very large graphs, so it still opens quickly) to cut line crossings. A "Group by type" checkbox
(on by default, not remembered) loosely groups characters, places, factions and the other types, and pinned entries
never move. Focus mode: click an entry, or press Space on it, to focus it. The entry and its direct connections stay
clear, everything else is dimmed, and relationship names show only for the focused entry's connections (hovering or
keyboard focus on an entry also shows its names). A focus bar below the graph shows "Focused: Name", "Open entry" and
"Clear focus" buttons and lists the connections as sentences. Click the background or "Clear focus" to clear. Enter or
double-click opens the entry, and a plain click no longer does. Checked by automated tests only, not yet in a real window.

The launch screen is now a bookshelf: the app opens on Home showing each book of the world standing on a shelf (its
cover, or a generated one, with chapter and word counts), a "+" book to add another, and the World book at the bottom
right. Click a book to make it active and start writing. A Shelf / Manage choice at the top switches to the existing
card manager (reorder, edit, covers, delete) and is remembered. Checked by automated tests only, not yet in a real window.

A new Chapters page lists every chapter of the active book as cards or as a list, with its word count, status, POV
character and summary. Filter by status and by POV; the filters and the cards/list choice are remembered. Edit status
and POV in place, and the summary in the cards layout (the list layout shows it read-only): changes are saved as you
go, and the Write page shows the same values without a reload. Click a chapter's title to open it in the editor. Checked by automated tests only, not yet in a real window.

The Read page now shows the chapter as pages at the book's trim size, with a page strip, Fit and zoom controls and
left/right arrow keys to turn pages. Two modes: Book view (just the pages) and Reference view (name highlights, legend and
character panel); switching keeps your page. Paragraphs keep their first-line indent, left/right indent, spacing, line
height and alignment, and a book's default applies to paragraphs with no formatting of their own. Page breaks are
approximate: the print engine decides the real ones when you export or print.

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
