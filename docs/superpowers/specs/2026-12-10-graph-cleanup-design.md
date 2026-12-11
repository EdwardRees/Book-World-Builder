# Graph cleanup — design

Part 5 of the feedback list. The World "Connections" graph (`src/routes/graph/+page.svelte`, `src/lib/graph.ts`) is hard to read: lines cross and overlap, relationship names are hard to read, and a world-building book can have many connections.

## Why

Every connection is drawn at once with its label, so in a dense world the labels pile up and lines cross. The reader needs to see the shape of the world *and* read the connections of one entry clearly.

## Goals

- Fewer crossing lines and fewer overlapping nodes and names in the automatic layout.
- Relationship names readable: shown for the entry you are looking at, not all at once.
- Still usable with many entries and connections.
- Nothing changes in saved data. Pinned positions, filters, the story-point slider and the List view keep working as they do now.

## Non-goals / anti-goals

- No clustering or merging of entries (approach C), no backend or database change, no change to the List view.
- Must not move a pinned node, and must not make the graph slower to open for existing worlds.
- Must not make the graph mouse-only: every new thing has a keyboard path and a text equivalent.

## Approaches considered

- **A. Tidy the picture:** label-aware spacing, group by type, labels only on hover or selection.
- **B. Focus mode:** pick an entry; everything else is dimmed; its connections and their labels are shown.
- **C. Auto-declutter:** clusters and merged lines. Most work, biggest visual change.
- **Chosen: A + B** (user's choice). C may come later if real use still feels crowded.

## Design

### Layout (`graph.ts`)

- **Label-aware spacing:** the collide force uses a per-node radius: the node radius plus half the label width (estimated from the name's length, capped), so neighbouring names stop overlapping. Link distance and charge scale up with node count, and the layout area grows with the node count instead of staying 900×600.
- **Group by type:** a weak pull toward a per-type anchor (types placed around a circle) keeps characters, places, factions and so on in loose regions. A "Group by type" checkbox, on by default, switches it. Toggling re-lays out from scratch and keeps pinned nodes where they are.
- **Fewer crossings:** the layout is tried from several fixed starting arrangements (rotations of the starting spiral) and the one with the fewest edge crossings, then fewest node overlaps, is kept. This is deterministic, so the same graph always gives the same picture. Above 300 nodes only one arrangement is tried, to stay fast.
- New pure helpers in `graph.ts`: `labelWidth(name)`, `countCrossings(nodes, links)`, `bestLayout(...)`, `typeAnchors(types, w, h)`.

### Focus mode (`+page.svelte`)

- Clicking a node (or pressing Space on it) **focuses** it. Focused: the node and its direct neighbours at full strength, all other nodes and edges dimmed (opacity ~0.15), the focused entry's edges drawn thicker with their labels shown with a background halo.
- With nothing focused, edge labels are hidden; hovering an edge or a node still shows that edge's / that node's labels, and each edge keeps its `<title>`.
- **Opening an entry moves:** Enter on a node, double-click, or the "Open entry" button in the focus bar opens it, as before. A plain click used to open it; that is the one behaviour change.
- A **focus bar** above the canvas shows "Focused: *Name*" with "Open entry" and "Clear focus" buttons, and lists that entry's connections as text sentences (`edgeSentence`) for screen readers and for reading without the canvas. Clicking the background or "Clear focus" clears it. The focus is not saved.
- Focus follows the filters: if the focused entry is filtered out, focus clears.
- Dimming is decoration only; every entry stays reachable by Tab and dragging/pinning works on dimmed nodes.

### Unchanged

Pinning, saving positions, "Release pins", Fit, pan/zoom, legend, List view, story-point slider, filters.

## Constraints

- Keep the existing accessibility behaviour (roles, labels, keyboard moves, live announcements); update the canvas hint text for the new click behaviour.
- Dimmed and highlighted states must still meet contrast for the focused text; focused edge labels use a halo (`paint-order: stroke`) as now.
- jsdom has no layout: layout maths is tested as pure functions in `graph.test.ts`; the page tests stub as the existing graph page tests do.

## Left to the builder

Exact opacity values, the label-width estimate (characters × px with a cap), the number of starting arrangements (suggested 6), the focus bar's styling, and the test fixtures.

## Needs a real-window look afterwards

Whether the layout is visibly cleaner on a large world, dimming strength in light and dark themes, and focus bar wrapping on narrow windows.
