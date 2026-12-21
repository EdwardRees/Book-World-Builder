# Entry groups (World → Entries)

## Intent
The writer wants to gather entries by hand into named groups in the Entries list, mainly characters by family
("Smith family", "Harrow family"), so a family reads together in the list. Manual only; nothing is inferred.

## Goals
- Create, rename, reorder, collapse and delete groups; drag entries in and out; Alt+Up/Down still reorders.
- An entry is in at most one group. Groups are per entry type (Characters, Places, ...).
- Order is saved: group order, and member order inside a group, and which entries are ungrouped.

## Non-goals / anti-goals
- No inference from Family entries or memberships (that was option B, not chosen).
- Not the `parent_id` field: it already means "place inside place" and must not be reused.
- A character in several groups is out of scope.
- Must not change how entries sort anywhere else (wiki, pickers, audit stay as they are).

## Approaches (chosen: 2)
1. Group name as text on each entry: least work, but no empty groups, awkward renames and group ordering.
2. **Own `entry_groups` table + `group_id` on entries (chosen):** real objects; costs a migration, backup and wasm rebuild.
3. Reuse `parent_id`: rejected, would corrupt place hierarchies.

## Design
- Migration `0016_entry_groups`: `entry_groups(id, world_id, entry_type, name, sort_order, collapsed)`;
  `entries.group_id` nullable, `ON DELETE SET NULL`. Existing entries stay ungrouped, so existing lists look unchanged.
- Commands (declared once in `wf_commands!`, listed in `generate_handler!`, mapped in `data/make.ts`):
  create/rename/delete group, set collapsed, reorder groups of a type, and move an entry into a group or out
  (with its position). `list_entries` stays alphabetical; `EntrySummary` gains `group_id`.
- Delete group: members become ungrouped (never deleted). Changing an entry's type clears its group.
- World page: for each type, groups render as collapsible headers (in group order) with members beneath, then
  an "Ungrouped" section. Drag an entry onto a group header or between members; "New group" button per type;
  group menu: rename, delete. Search/filter show matches with their group name and disable reordering, as now.
  "Sort A-Z" sorts within each group. Collapsed state is saved.
- Backup/restore and the wasm build include the new table and column (follow how `sibling_links` was added).
- Tests: Rust (migration on an old DB, commands, deletion, type change), page tests (render, drag, keyboard, rename).
- Docs: IDEA.md schema, README, CHANGELOG.

## My calls (change if wrong)
- Groups are per type, so the same "Smith" can be made again under Places if wanted.
- New entries are created ungrouped, at the end of "Ungrouped".
- Dragging onto a collapsed group's header adds the entry at the end of that group.
- Keyboard: Alt+Up/Down moves within a group; a "Move to group..." menu on each entry moves between groups
  (drag alone would not be accessible).

## Left to the builder
Exact visual styling, announcement wording for screen readers, and migration/test details.
