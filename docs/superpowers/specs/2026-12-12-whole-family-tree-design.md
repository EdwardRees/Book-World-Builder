# Whole family option on the Family tree — design

Approved by the user in conversation (2026-12-12): an option on the existing Family page, no separate page.

## Intent
Let a writer see the whole family around a character on the tree: siblings, aunts and uncles, cousins, nieces and nephews, and the partners and children of all of them, not only parents, children and partners.

## Goals
- A "Whole family" checkbox beside "Include spouses' families" (default off, so existing trees do not change).
- When on, for each ancestor shown (up to the ancestor generations setting) the tree also shows all that ancestor's descendants, down to the focus's generation plus the descendant generations setting. So ancestors=2, descendants=0 shows grandparents and everyone descended from them down to the focus's generation (siblings, aunts/uncles, cousins); descendants=1 adds their children (nieces/nephews, cousins' children).
- Those people's partners and each child's other parent are included, as for the current tree. All link kinds count (adoptive, step, foster...); dashed styling unchanged. "Include spouses' families" still works on top.
- A cap of 150 people keeps the tree readable; people nearest the focus (fewest total steps up and down) are kept; a note says "Showing the nearest 150 of N people" when the cap is hit.

## Non-goals
A separate page; a whole-world view of unconnected families; changing stored data; changing layout, pinning, outline, exports or the "as of chapter" slider (they work on the bigger graph as they do now).

## Approaches
1. **Chosen:** extend `get_family_graph` with a `whole_family` flag and add the option to the existing page.
2. Separate page: duplicates the layout code. Rejected.
3. Make whole family the default: changes every existing tree. Rejected.

## Design
- Backend: `get_family_graph(conn, entry_id, ancestors, descendants, include_spouse_families, whole_family, as_of)`; command `get_family_graph_cmd` gains `wholeFamily: bool` (camelCase arg, optional/default false for old callers). `FamilyGraph` gains `truncated_from: Option<usize>` (total people before the cap, only when capped). Inclusion order for the cap: focus first, then by combined distance (steps up + steps down; ties favour descendants over ancestors' lines), then name, then id; partners and co-parents of a kept person are kept with them.
- TS: `getFamilyGraph(entryId, ancestors, descendants, includeSpouseFamilies, wholeFamily?, asOfChapterId?)` — NOTE the new parameter goes before `asOfChapterId`; update the single page call and the tests. `FamilyGraph.truncated_from?: number | null`.
- Page: `wholeFamily` state, checkbox "Whole family" with the same re-load effect, the cap note shown under the summary line and included in the screen-reader summary; the List/outline view uses the same graph.

## Left to the builder
Exact cap note wording within the above; how to order ties.
