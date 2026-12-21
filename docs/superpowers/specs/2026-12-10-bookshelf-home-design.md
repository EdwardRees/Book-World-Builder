# Bookshelf home — design

Part 4 of the feedback list (after import formatting, the Read page view and the chapter dashboard).

## Intent

The user wants a bookshelf home screen showing all their projects, with a book at the bottom right that opens the world / almanac / bible. It becomes the screen the app opens on.

## Decided with the user

- "Projects" means the books in the current world (the app has one world at a time, with several books in it, like a series). No multi-world switching is added.
- **Approach C:** `/home` gets two views, **Shelf** (default) and **Manage** (the existing cards, unchanged). A toggle switches between them and the choice is remembered.
- The bottom-right book is a single link to the World **Entries** page (`/world`).
- **The shelf is the launch screen:** `/` redirects to `/home` instead of `/write`.

## What exists today

`/home` ("Your world") renders `BookManager`: a card per book with create, rename, reorder (buttons), delete-with-impact-warning and cover set/clear. Book data comes from `manuscript.books` (`BookSummary`: title, subtitle, author, series_order, chapter_count, word_count, last_edited, cover_asset_id). Covers are loaded through `data.getAsset` / `assetUrl` into a `covers` map keyed by book id. Opening a book calls `manuscript.switchBook(id)` then goes to `/write`. `/` currently redirects to `/write`. The nav lists Home under the Book area.

## Goals

- Shelf view: books in story order (`series_order`) standing on shelf rows. Each book shows its cover image if it has one, otherwise a generated spine/cover from the title (colour derived deterministically from the book id, title in the readable colour for contrast). The active book is marked (not by colour alone: an "Active" label or marker as well).
- Under or beside each book: title, chapter count, word count (reuse `plural`). Subtitle/author/last edited shown on hover/focus or in an accessible description, not crowding the shelf.
- Clicking a book makes it active and opens it in Write (same as `open()` today).
- A "+" book slot at the end of the shelf creates a new book (same flow as today: asks for title, then makes it active).
- The bottom-right "World" book is a link to `/world` with a visible label ("World") and an accessible name ("Open the world: entries, wiki and bible"). It is always present, even with zero books.
- A Shelf / Manage toggle (radio group or tabs) at the top. Manage shows the existing `BookManager` exactly as today. The chosen view is remembered in settings (key `home_view`, parsed with a safe default of `shelf`).
- `/` redirects to `/home`. Everything else that already navigates to `/write` explicitly is unchanged.

## Non-goals

- Multiple worlds / a world picker. (Superseded 2026-12-21 by `2026-12-20-book-series-design.md`: each standalone book now has its own world and the shelf groups series; the original text is kept as written.)
- Drag-and-drop reordering on the shelf (the Manage view keeps the reorder buttons).
- Editing titles, covers or deleting from the shelf view.
- Separate shelf entries for Bible, Glossary or other world pages (one World book only).
- A 3D or animated shelf; styling stays flat and theme-aware.

## Anti-goals

- Losing any management capability that exists today (all stay in Manage).
- A launch screen that traps a returning writer: getting from the shelf into the last-worked book must be one click, and the active book is obvious.
- Colour as the only signal; text in covers/spines that fails contrast.

## Approaches considered

- **A:** replace `/home` with the shelf and rebuild management on it. More rebuilt code, risk to working features.
- **B:** a separate `/shelf` route beside the existing page. Two pages for the same books.
- **C (chosen):** one page, two views; shelf is display-only; management untouched.

## Design

- New component `src/lib/components/BookShelf.svelte` (props only, like `BookManager`): `books`, `activeId`, `covers`, `onopen(bookId)`, `oncreate()` (asks the host to start creating a book), and a `worldHref` string. Pure helpers in `src/lib/bookshelf.ts`: `spineColors(bookId): { bg: string; fg: string }` (deterministic, with the foreground chosen for contrast against the background), `shelfRows(books, perRow)` if rows are wrapped in JS (builder may instead use CSS flex-wrap with a shelf line per row).
- `src/routes/home/+page.svelte` gains the view toggle and renders either `BookShelf` or the existing `BookManager`, with all existing wiring kept. "+" on the shelf switches to Manage with the create form open, or opens the same create prompt, whichever needs less new code (builder's call; the outcome is a new book made active).
- `src/routes/+page.ts` redirects to `/home`.
- Settings: `homeView` (`'shelf' | 'manage'`, default `'shelf'`), key `home_view`, setter `setHomeView`, like `readMode` (a failed save keeps the in-memory value).
- Page heading and lead text updated to suit both views; the web (WASM) build gets this for free (no backend change).
- Accessibility: the shelf is a list of books (`ul`/`li`), each book a button with an accessible name including title, chapter count and whether it is active; the World book is a link; the toggle is a labelled radio group; focus rings visible; works with keyboard only.

## Left to the builder

- Exact shelf styling, book proportions, spine typography and shelf-line drawing using theme variables.
- Row wrapping strategy and responsive behaviour.
- How "+" hands off to creation.

## Review focus

- Zero books, one book, and many books (wrapping across rows; very long titles; titles with no spaces).
- A book with no cover vs a cover whose image fails to load (falls back to the generated spine).
- Colour contrast of generated spines in both light and dark themes.
- First launch of the web build and desktop build: `/` → `/home` works, the active book is correct, the World link works even before any book exists.
- A remembered `home_view` of garbage or missing falls back to `shelf`.
- The toggle must not lose a half-filled create form or an open cover editor in Manage when switched away and back (acceptable: they reset; unacceptable: data loss — nothing is saved until submitted).
