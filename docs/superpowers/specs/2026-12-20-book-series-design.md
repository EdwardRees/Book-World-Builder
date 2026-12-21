# Books as their own worlds, linked into series

Status: built in Plans A and B (standalone books, series, join/combine); Plan C (leave a series) is not built yet.

## Intent
Each book should be its own world: its characters, places, families and timeline belong to that book alone. Books
can be linked into a series, and then they share one world, so characters carry across the series. Unlinked books
stay independent. Today the app has one world holding every book, so all books share all characters, and there is
no way to keep books apart.

## Goals
- A new book starts as a standalone book with its own world.
- A series is a group of books that share one world (this is today's world model, now visible and optional).
- Add a standalone book to a series later, with a review step for characters that appear in both.
- Take a book out of a series; it becomes standalone and nothing is lost from the series.
- The bookshelf shows series (books grouped in story order) and standalone books.
- Existing data keeps working: an existing database becomes one series holding its current books.
- Desktop and web builds behave the same.

## Non-goals / anti-goals
- No cross-world references and no syncing copies (see Approaches). One entity lives in exactly one world.
- Merging two series into one is out of scope. (To combine them, detach a book and join it.)
- Nothing merges automatically: a character is only merged when the writer says so.
- Never delete writer data silently. Join and leave take an automatic backup first and are one transaction.
- Not a redesign of per-book states, spoiler rules or story order; they keep working inside a series.

## Approaches (chosen: 1)
1. **Series is the world (chosen).** Reuses all world-scoped data and the same-world checks in Rust. New work is
   the series level in the UI, create/open flows, join and leave. Cost: a "series" is a world; sharing only some
   characters across books is not supported.
2. World per book, series copies characters: matches "bound to the book" literally but needs syncing copies and
   reworks the same-world checks. Rejected.
3. World per book with cross-world references: no duplicates but every FK, check, spoiler and story-order rule
   must learn references. Rejected as the riskiest.

## Design
- **Vocabulary.** In the UI, a world with more than one book, or one the writer explicitly named as a series, is
  a "series"; any other world with one book is just that book (standalone). The explicit flag needs one column
  (`worlds.is_series`, default 0; migration 0017 sets it to 1 for worlds that already have 2+ books). No new table is required; `worlds` remains the container. Add `worlds.name` use as the series
  title (already exists; builder to confirm it is editable), shown only when the world has 2+ books.
- **Create.** "New book" on the shelf creates a new world plus book (standalone). "Add book to this series" on a
  series creates a book inside that world (today's `create_book`). `ensure_default_book` keeps its meaning for an
  empty database.
- **Active book and world.** The active world stays derived from the active book (`active_book_id`); nothing
  about the active-book plumbing changes. The World page and everything else keep reading the active book's world.
- **Join a series** (`join_series(book_id, target_world_id)`): allowed only when the book's world has exactly this
  one book and the target is a different world.
  1. Preview command returns, for the book's entries, candidate matches in the target world by same type and
     matching name or alias (case-insensitive), plus counts of what would move.
  2. The writer chooses per match: **merge** into the series entry, or **keep separate**. Unmatched entries move
     as they are. Default for every match is "keep separate" so an unreviewed join never merges.
  3. Apply, in one transaction after an automatic backup: move the book (`books.world_id`, `series_order` at the
     end), then re-point every world-scoped row of the old world to the target world (entries, groups, aliases'
     owners, tags, relationships, memberships, family and sibling links, partnerships, maps, glossary, assets,
     templates, calendars, timeline events, boards, facts, view layouts, search index rows). For merged pairs:
     fold aliases, tags and links into the surviving series entry, re-point chapter references (`pov_entry_id`,
     `location_entry_id`, mentions, per-book states, relationships, family links, timeline) to it, drop duplicates
     the unique constraints would reject, then delete the merged-away entry. Delete the emptied old world.
  Join targets include existing series *and* other standalone books ("Combine with <title>"). Combining two
  standalone books creates a series and asks for its name in the same dialog; the book being acted on is placed
  first in story order unless reordered after.
  4. Name clashes on things that are unique per world (glossary terms, slugs, tags, calendars) get a
     deterministic rename or merge rule; the builder decides and lists it in the report.
- **Start new series with this book.** Decided: a menu action on a standalone book. It names a new series (the
  book's world becomes a series of one) so the writer can then use "Add book to this series" on it. It changes
  only the series name and shelf display, no data moves; a series of one shows its series name with the book under
  it. Leaving never clears `is_series` on the series left behind.
- **Leave a series** (`leave_series(book_id)`): allowed when the world has 2+ books. Creates a new world, moves the
  book into it, and *copies* into it every entry the book uses (mentions, POV, location, per-book state,
  timeline/relationship/family rows that reference its chapters or those entries) with the rows that connect
  them. Originals stay in the series. Same backup and single transaction.
- **Shelf.** Series render as a labelled group of their books in story order, with "Add book to series", rename
  series, and a menu per book (Join a series..., Leave series). Standalone books are shown as today. Reordering
  works within a series. The Manage view mirrors this.
- **Deleting.** Decided: a standalone book can be deleted. Deleting the only book of a world deletes the whole
  world (entries, maps, assets). The confirm dialog says so plainly and lists counts, and an automatic backup is
  taken first. If that was the last book in the database, `ensure_default_book` creates a fresh blank book. For a
  book in a series, the impact warning names what is shared with the other books (deleting it keeps the series).
- **Migration `0017`.** Adds `worlds.is_series` and sets it to 1 for existing worlds with 2+ books, so an existing
  multi-book database still looks like one series. Existing one-book worlds stay standalone.
- **Command surface.** New commands are declared once in `wf_commands!`, listed in `generate_handler!`, mapped in
  `data/make.ts`, and available in the web build (`dispatch.rs`, wasm rebuild).
- **Tests.** Rust: create standalone, join with merge and with keep-separate, uniqueness clashes, chapter
  references after a merge, leave then verify the copy, refusing invalid joins, backup taken, rollback on
  failure, an old database. Page tests: shelf grouping, join review flow, leave flow.
- **Docs.** IDEA.md and README data-model notes, `docs/superpowers/specs/2026-12-10-bookshelf-home-design.md`
  marked superseded where it says multi-world is a non-goal, CHANGELOG.

## My calls (change if wrong)
- Match candidates by same type plus name or alias; the writer decides each one; the default is keep separate.
- Only a standalone book can join a series; a book in another series must leave first.
- Leaving copies only what the book uses, not the whole series world.
- "Series" is a world with 2+ books or one flagged `worlds.is_series`; no separate series table. Combine and
  "Start new series" set the flag; leaving a series never clears it on the series left behind (a series with one
  book left stays a named series); the new world made by leaving has the flag 0.
- Merge keeps the series entry's name, summary, fields, image and group. The incoming entry's body is appended
  under a divider ("From <book title>") and any differing fields/summary are appended there too, so nothing the
  writer wrote is dropped. Per-book states of the incoming entry are kept (they belong to its book).
- Leave copies the closure of what the book uses: entries it mentions, is POV/location of, or has a per-book state
  for; their aliases, tags, group (recreated), images; relationships, memberships, family/sibling links and
  partnerships where *both* ends are copied; timeline events and facts tied to the book's chapters or only to
  copied entries. Maps, glossary terms, calendars and templates are copied if the book references them, otherwise
  left in the series. Rows linking to an uncopied entry are not copied. Body-text links to uncopied entries
  become plain text.
- Naming: a new standalone book's world takes the book's title. A leaving book's new world takes its title. A
  joined world keeps the target series' name. A series name is only shown for 2+ books, and an old default
  "My World" name is shown as "Untitled series" until the writer renames it.
- Upgrade: no rename; migration 0017 only flags existing multi-book worlds as series. An existing 1-book database shows as a standalone book; an existing
  multi-book database shows as one series.
- Frontend: every world-scoped store resets when the active book's world changes (switching to a book in a
  different world reloads entries, tags, boards, search). Import runs against the active book's world. The
  builder should treat this as its own phase, since stores may assume one world per session.

## Left to the builder
Match scoring details, the exact rule for per-world unique clashes, exact shelf styling and wording, and how the
review step is laid out.
