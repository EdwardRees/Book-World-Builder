# Bookshelf Home Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make `/home` a bookshelf (Shelf view by default, existing cards as a Manage view), with a bottom-right World book linking to `/world`, and make it the launch screen.

**Architecture:** Pure helpers (spine colours, view parsing) plus a props-only `BookShelf` component; the home route hosts a Shelf/Manage toggle (remembered in settings) and keeps `BookManager` untouched; `/` redirects to `/home`. No backend change.

**Tech Stack:** Svelte 5 / SvelteKit, vitest + jsdom. Existing `$lib/themes/contrast.ts` (`contrastRatio`, `parseColor`, `toHex`).

**Spec:** `docs/superpowers/specs/2026-12-10-bookshelf-home-design.md`

## Global Constraints

- No backend, database or Tauri/WASM command changes.
- `BookManager.svelte` and all management behaviour stay exactly as today (Manage view).
- Colour is never the only signal for the active book (text label too); generated spine text meets WCAG AA contrast (4.5:1) against its background.
- Persisted choice goes through the settings store like `readMode` (`data.setSetting`; a failed save keeps the in-memory value); key `home_view`, values `'shelf' | 'manage'`, default `'shelf'`, garbage falls back to `'shelf'`.
- Existing tests are not edited to pass, EXCEPT `src/routes/home/home.page.test.ts`, whose existing cases exercise the cards and must now put the page in Manage view (mock `settings.homeView = 'manage'`); that is a legitimate consequence of the new default and must be reported.
- Plain text only for titles (no `{@html}`).

## Review Focus

- Zero books, one book, many books (wrapping); very long titles and titles with no spaces never overflow their book.
- A book without a cover, and a cover whose image fails to load → generated spine.
- Spine contrast in light and dark themes (helper must return AA-passing foregrounds for any book id).
- `/` redirects to `/home`; World link works with zero books.
- Garbage/missing `home_view` → shelf.
- Switching Shelf↔Manage loses nothing that was saved; "+" ends with a new book made active.

---

### Task 1: Helpers and the remembered view

**Files:**
- Create: `src/lib/bookshelf.ts`, `src/lib/bookshelf.test.ts`
- Modify: `src/lib/stores/settings.svelte.ts`, `src/lib/stores/settings.test.ts`

**Interfaces:**
- Produces:
  - `type HomeView = 'shelf' | 'manage'`; `parseHomeView(v: string | undefined | null): HomeView` (anything but `'manage'` → `'shelf'`)
  - `spineColors(bookId: string): { bg: string; fg: string }` — deterministic from the id (same id → same result), bg a hex colour from a muted palette/hue hash, fg `#ffffff` or `#111111` chosen as whichever has the higher `contrastRatio` against bg; the result always has ratio ≥ 4.5.
  - `settings.homeView: HomeView` (default `'shelf'`), loaded from `home_view` via `parseHomeView`, `setHomeView(v)` following `setReadMode` (failed save keeps value).

- [ ] **Step 1: Failing tests** (`bookshelf.test.ts`): `parseHomeView` — `'manage'`→manage; undefined, `''`, `'cards'`, `'SHELF'`→shelf. `spineColors` — same id twice equal; different ids usually differ (e.g. 20 ids give ≥ 5 distinct bg); for 200 generated ids `contrastRatio(fg,bg) >= 4.5` and both are `#rrggbb`. Settings tests mirroring the `readMode` ones: default `'shelf'`; loads `'manage'` from stored `home_view`; garbage → shelf; setter persists via `setSetting('home_view', v)`; a rejecting `setSetting` keeps the in-memory value (reset state in `beforeEach` so this test can really fail; verify by temporarily removing the try/catch).
- [ ] **Step 2:** Run `pnpm vitest run src/lib/bookshelf.test.ts src/lib/stores/settings.test.ts`; expect FAIL.
- [ ] **Step 3: Implement** the helpers (hash the id to a hue; keep saturation/lightness in a band; convert to hex; pick fg by contrast) and the settings field/setter.
- [ ] **Step 4:** Run those tests and `pnpm check`; expect PASS, 0 errors.
- [ ] **Step 5: Commit** `feat(home): shelf helpers and remembered home view`.

---

### Task 2: The BookShelf component

**Files:**
- Create: `src/lib/components/BookShelf.svelte`, `src/lib/components/BookShelf.test.ts`

**Interfaces:**
- Consumes: Task 1 `spineColors`; `plural` from `$lib/books`; `BookSummary` from `$lib/types`.
- Produces: `<BookShelf books activeId covers onopen oncreate worldHref />` with props `books: BookSummary[]`, `activeId: string | null`, `covers?: Record<string, { assetId: string; url: string | null; alt: string }>`, `onopen: (bookId: string) => void`, `oncreate: () => void`, `worldHref: string`.

Behaviour (the implementer writes the markup/CSS; theme variables only):
- A `ul` of books in `series_order`; each `li` holds a `button` whose accessible name is `"<title>, <N chapters>, <M words>"` plus `", active book"` for the active one, and which calls `onopen(book_id)`. Visible: the cover `img` (with its `alt`) when `covers[id].url` exists and loads, else the generated spine/cover (`spineColors`, title text, `overflow`-safe: long titles and unbroken strings wrap/clamp inside the book); the title, chapter and word counts under the book; an "Active" text marker on the active book.
- Cover load failure (`onerror`) switches that book to the generated cover.
- A final "+" book button, accessible name "Add a book", calling `oncreate()`.
- A bottom-right "World" book: an `<a href={worldHref}>` with visible text "World" and accessible name "Open the world: entries, wiki and bible". Always rendered, including with zero books.
- Subtitle/author/last-edited (`formatEdited`) are available as the button's `title`/description, not crowding the shelf.
- Shelf lines drawn per wrapped row using CSS (flex-wrap + a line under each row; builder's call how).

- [ ] **Step 1: Failing tests** (`BookShelf.test.ts`): renders a list item per book in `series_order` (pass them unsorted); accessible names include counts and "active book" only for the active one; clicking a book calls `onopen` with its id; "+" calls `oncreate`; World link has the given href, text "World" and the stated accessible name, and is present with `books=[]`; cover image rendered with alt when a url is given, and after firing an `error` event on it the generated cover shows instead; a title like `'A'.repeat(300)` renders without throwing and the title is in the DOM as text (not HTML: a title `<b>x</b>` appears literally); the active book shows the "Active" text.
- [ ] **Step 2:** Run `pnpm vitest run src/lib/components/BookShelf.test.ts`; expect FAIL.
- [ ] **Step 3: Implement** the component per the behaviour list.
- [ ] **Step 4:** Run the test file and `pnpm check`; expect PASS, 0 errors.
- [ ] **Step 5: Commit** `feat(home): BookShelf component`.

---

### Task 3: Home page toggle, launch redirect, docs

**Files:**
- Modify: `src/routes/home/+page.svelte`, `src/routes/home/home.page.test.ts`, `src/routes/+page.ts`, `CHANGELOG.md`, `README.md`
- Create: `src/routes/home/home.shelf.test.ts`

**Interfaces:**
- Consumes: Task 1 `settings.homeView/setHomeView`, `parseHomeView`; Task 2 `BookShelf`.

- [ ] **Step 1: Failing tests** (`home.shelf.test.ts`, mocking like `home.page.test.ts`, plus a mocked `$lib/stores/settings.svelte` with `homeView`/`setHomeView`):
  - default (`homeView: 'shelf'`): shelf shown (books as list items, World link `href="/world"`), the cards manager (`Add a book` form heading) NOT shown; a labelled radio group "View" with "Shelf" and "Manage".
  - choosing "Manage" calls `setHomeView('manage')` and shows `BookManager`; with `homeView:'manage'` the shelf is absent.
  - clicking a shelf book calls `manuscript.switchBook(id)` then `goto('/write')`.
  - clicking "+" on the shelf switches to Manage (`setHomeView('manage')`) and focuses `#new-book-title`; submitting a title there creates the book and makes it active (existing flow).
  - a cover url is passed through from the same covers loading as before (a book with `cover_asset_id` shows its image in the shelf).
  - redirect: import `load` from `src/routes/+page.ts` and assert it throws a redirect whose `location` is `/home` and status 307 (SvelteKit `redirect` throws an object with `status` and `location`).
- [ ] **Step 2:** Run `pnpm vitest run src/routes/home`; expect FAIL.
- [ ] **Step 3: Implement:** `+page.ts` redirects to `/home`; the home page reads `settings.homeView`, renders the radio group and either `BookShelf` (`worldHref="/world"`, `onopen={open}`, `oncreate` → set Manage then focus the title input after `tick`) or the existing `BookManager` with all current props; keep the existing covers loading, `onMount` flush/refresh, and handlers. Update the heading/lead text to suit both views. Update `home.page.test.ts` only to set the mocked `settings.homeView = 'manage'` (add the settings mock) so its existing assertions run in Manage view.
- [ ] **Step 4:** Add a CHANGELOG entry and one README bullet: bookshelf home is now the launch screen (Shelf view, Manage view, World book bottom-right); say it was checked by automated tests only, not yet in a real window. Run `pnpm test`, `pnpm check`; report counts. List for a human to eyeball: shelf look and wrapping at several window widths, long titles, spine contrast in light/dark themes, cover images, keyboard use, first launch on desktop and web.
- [ ] **Step 5: Commit** `feat(home): bookshelf home as the launch screen`.
