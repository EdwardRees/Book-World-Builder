# Graph Cleanup Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the World Connections graph readable: a cleaner automatic layout (fewer overlaps and crossings, optional grouping by type) and a focus mode that shows relationship names only for the entry you are looking at.

**Architecture:** Pure layout helpers live in `src/lib/graph.ts` (tested without a DOM). The page `src/routes/graph/+page.svelte` uses them and adds focus state, a focus bar and dimming. `PanZoomCanvas.svelte` gets one small optional callback for background clicks. No backend, database or saved-data change.

**Tech Stack:** Svelte 5, TypeScript, d3-force, Vitest (jsdom).

**Spec:** `docs/superpowers/specs/2026-12-10-graph-cleanup-design.md`

## Global Constraints

- No backend, DB, `types.ts` or adapter change. Pinned positions (`view_layout` rows for `'graph'`) keep their meaning; a pinned node is never moved by layout (`fx`/`fy`).
- The layout is deterministic: the same graph, pins and options always give the same positions (no `Math.random`).
- Keep existing accessibility: node `role="link"`, `aria-label`, arrow-key moves with live announcements, Esc returns to the stage, List view unchanged.
- Every new control has a keyboard path and a text equivalent (focus bar lists the focused entry's connections as sentences).
- Layout work above 300 nodes tries one starting arrangement only.
- Commit trailer: `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Never commit `.superpowers/`.
- Run `pnpm test` and `pnpm check` at the end of every task; both must stay clean.

## Review Focus

- Empty graph, a single node, and a node whose edge points at itself (`from === to`): layout and crossing count must not crash or divide by zero.
- A very long entry name: its spacing is capped so one name cannot blow the layout apart.
- Two or more parallel edges between the same pair: crossings must not count edges that share an endpoint.
- The focused entry is filtered out (type unticked, slider moved): focus clears, no stale dimming, no stale focus bar.
- Every node pinned: layout leaves all of them exactly where they are.
- A big graph (about 400 nodes): opens without trying more than one arrangement.

---

### Task 1: Layout helpers in `graph.ts`

**Files:**
- Modify: `src/lib/graph.ts` (the `// ---- Layout ----` section)
- Test: `src/lib/graph.test.ts`

**Interfaces:**
- Consumes: existing `Graph`, `LayoutNode`, `LayoutLink`, `layoutInput`, `makeSimulation`, `nodeRadius`, `EntryType`.
- Produces (exported):
  - `labelWidth(name: string): number` — estimated pixel width of the name label: `Math.min(160, name.length * 7)`; `0` for an empty name.
  - `layoutSize(nodeCount: number): { width: number; height: number }` — `{900, 600}` up to 20 nodes; above that both grow with `Math.sqrt(nodeCount / 20)`, capped at 4×.
  - `typeAnchors(types: EntryType[], width: number, height: number): Map<EntryType, { x: number; y: number }>` — one type alone sits at the centre; several are spaced evenly on a circle of radius `0.3 * min(width, height)` around the centre, in the order given.
  - `countCrossings(nodes: { id: string; x: number; y: number }[], links: { source: string; target: string }[]): number` — number of pairs of straight edges that properly intersect. Edges that share an endpoint, and self-loops (`source === target`), are never counted. Works on ids (links here are the pre-simulation id form).
  - `interface LayoutOptions { groupByType?: boolean; types?: Map<string, EntryType>; attempts?: number }`
  - `makeSimulation(nodes, links, width, height, opts?: { types?: Map<string, EntryType>; groupByType?: boolean })` — keeps its current return type and behaviour when `opts` is omitted. With `opts`: `LayoutNode` gains an optional `r?: number` (collision radius, set by `layoutInput`) and `forceCollide` uses `(n) => n.r ?? 34`. Link distance becomes `110 * Math.max(1, Math.sqrt(nodes.length / 20))`, charge `-380` likewise scaled. When `groupByType` is true and `types` is given, the `x`/`y` forces pull each node toward its type's anchor (strength 0.12) instead of the centre (strength 0.06).
  - `layoutInput(g, pins?)` — unchanged signature; each node additionally gets `r = nodeRadius(n.degree) + Math.min(labelWidth(n.name), 160) / 2 * 0.6 + 6` (the 0.6 because names sit below the node, so only part of their width competes for room).
  - `bestLayout(g: Graph, width: number, height: number, pins?: ReadonlyMap<string, {x:number;y:number}>, opts?: LayoutOptions): Layout` — runs the simulation to rest from `attempts` (default 6; forced to 1 when `g.nodes.length > 300`) different starting arrangements and returns the layout with the fewest `countCrossings`, ties broken by fewest node-pair overlaps (distance < sum of their `r`), then by the earliest attempt. Starting arrangement `k` places each unpinned node on a circle of radius `0.25*min(width,height)` around the centre so that the node order is rotated by `k` slots round the circle (node `i` takes slot `(i + k) % n`). Deterministic. `computeLayout` stays as is (existing callers/tests).

- [ ] **Step 1: Write the failing tests** in `graph.test.ts`:
  - `labelWidth('')` is 0; `labelWidth('Mira')` is 28; a 100-character name is 160.
  - `layoutSize(5)` equals `{900,600}`; `layoutSize(80).width` is 1800; `layoutSize(100000).width` is 3600.
  - `typeAnchors(['character'], 900, 600)` has the centre `{450,300}`; for `['character','place']` the distance between the two anchors equals `2 * 0.3 * 600`.
  - `countCrossings`: an X of two edges between four nodes → 1; two edges sharing a node → 0; a self-loop plus any edge → 0; no edges → 0.
  - `bestLayout`: on a 4-node graph (square a-b-c-d-a plus both diagonals a-c, b-d) the result's crossings is ≤ that of attempt 0 alone (`attempts: 1`); same inputs twice give identical positions; with every node pinned the output positions equal the pins exactly; an empty graph returns empty nodes; a one-node graph does not throw; `attempts` is forced to 1 above 300 nodes (build a 301-node chain and assert it returns in one call without throwing — do not time it).
  - `layoutInput` gives longer names a larger `r` than shorter names with the same degree, and the cap holds (a 100-char name and a 200-char name have equal `r`).
- [ ] **Step 2:** Run `pnpm vitest run src/lib/graph.test.ts` — expect FAIL (functions missing).
- [ ] **Step 3:** Implement the above in `graph.ts`. `GraphNode` already has `name`, `type`, `degree`. Keep `makeSimulation`'s existing three-force behaviour when `opts` is omitted so the existing tests still pass.
- [ ] **Step 4:** Run `pnpm vitest run src/lib/graph.test.ts` — expect PASS; then `pnpm test` and `pnpm check`.
- [ ] **Step 5: Commit** — `git add src/lib/graph.ts src/lib/graph.test.ts && git commit -m "feat(graph): label-aware spacing, type anchors and best-of-several layout"` (with trailer).

---

### Task 2: Use the new layout on the page; group-by-type toggle; background click

**Files:**
- Modify: `src/routes/graph/+page.svelte` (`buildLayout`, constants `W`/`H`, controls, key for re-layout)
- Modify: `src/lib/components/PanZoomCanvas.svelte`
- Test: `src/routes/graph/graph.page.test.ts`

**Interfaces:**
- Consumes: Task 1's `bestLayout`, `layoutSize`, `makeSimulation` opts, `typeAnchors`.
- Produces:
  - `PanZoomCanvas` optional prop `onbackground?: () => void`, called from the stage's pointer-up when the pointer went down and up on the stage without panning (moved less than the existing 3px threshold) and the event target is not inside a node (nodes already stop propagation on pointerdown, so no extra check is needed beyond "pointer was tracked and `pan` never moved"). Existing behaviour is otherwise unchanged.
  - Page state `groupByType = $state(true)`; a checkbox "Group by type" in the controls (own `<fieldset>` legend "Layout", label text "Group by type").

- [ ] **Step 1: Write the failing tests** in `graph.page.test.ts`:
  - "Group by type" checkbox exists and is checked by default; unticking it re-lays out (node positions change for a fixture with two types and an edge between them) and a pinned node stays where it was.
  - Existing tests in the file still pass unchanged (positions of pinned nodes, arrow-key moves, release pins).
  - `PanZoomCanvas` background click: a pointerdown and pointerup on the viewport with no movement calls `onbackground` once; a drag of more than 3px does not. (Add to a new `src/lib/components/PanZoomCanvas.test.ts`, or the existing test file for it if one exists — check first with `ls src/lib/components | grep PanZoom`.)
- [ ] **Step 2:** Run the two test files — expect FAIL on the new tests only.
- [ ] **Step 3:** In `+page.svelte`: replace the fixed `W`/`H` use in `buildLayout` and the initial `stage` with `layoutSize(graph.nodes.length)`; when no node has a previous position (`before` empty or `fresh`), build the layout with `bestLayout(g, width, height, pins, { groupByType, types })` where `types` maps node id to `EntryType`, and use its nodes/links to create the live simulation for later drags (`makeSimulation(..., { types, groupByType })`); otherwise keep the current incremental path with the new `makeSimulation` options. Include `groupByType` in the re-layout `key` and, when it changes, call `buildLayout(g, true)`. Add the checkbox. Implement `onbackground` in `PanZoomCanvas` (track whether the pan exceeded the threshold) and pass nothing from the page yet.
- [ ] **Step 4:** Run the two test files, then `pnpm test` and `pnpm check` — expect PASS.
- [ ] **Step 5: Commit** — `feat(graph): spaced layout on the page, group-by-type toggle`.

---

### Task 3: Focus mode

**Files:**
- Modify: `src/lib/graph.ts` (add `focusSets`)
- Modify: `src/routes/graph/+page.svelte`
- Test: `src/lib/graph.test.ts`, `src/routes/graph/graph.page.test.ts`

**Interfaces:**
- Consumes: Task 2's `onbackground`, existing `edgeSentence`, `edgeText`, `openEntry`.
- Produces:
  - `focusSets(g: Graph, id: string | null): { nodes: Set<string>; edges: Set<string> } | null` — `null` when `id` is null or not a node of `g`; otherwise the id plus its direct neighbours, and the ids of every edge touching `id`.
  - Page state `focusId = $state<string | null>(null)`; derived `focus = focusSets(graph, focusId)`; an `$effect` clears `focusId` when it is no longer a node of `graph`.

**Behaviour to implement (exact):**
- A pointer click with no movement on a node (`createNodeDrag`'s `click`) **focuses** it (clicking the focused node again clears focus). Space on a node focuses it. **Enter** on a node, double-click on a node, and the focus bar's "Open entry" button call `openEntry`. Esc on a node still returns to the stage.
- `onbackground` clears focus; so does the focus bar's "Clear focus" button.
- Rendering: with `focus` set, nodes not in `focus.nodes` get class `dim` (opacity 0.15), edges not in `focus.edges` get `dim` (opacity 0.1); edges in `focus.edges` get class `hot` (stroke-width 2.6) and their label text is shown. With no focus, edge labels are hidden except for the hovered edge/node's edges (`:hover` / `:focus-within` styling is acceptable, or a `hoverId` state — builder's choice) and every edge keeps its `<title>`. Node labels (`.nlabel`) are never hidden.
- Focus bar (`<div class="focusbar">`, shown only with focus, `role="region"` `aria-label="Focused entry"`): text "Focused: *Name*", buttons "Open entry" and "Clear focus", and a `<ul>` of the focused entry's connections, each as `edgeSentence(e, nodeById)`. Focusing announces "Focused on *Name*; N connections shown" in the existing `.moves` live region; clearing announces "Focus cleared".
- Update the canvas hint paragraph and the canvas `label` text: Tab to an entry; Space or click focuses it and shows its connections; Enter or double-click opens it; arrow keys move it.
- Dimmed nodes remain tabbable and draggable.

- [ ] **Step 1: Write the failing tests.**
  - `graph.test.ts`: `focusSets` — null id → null; unknown id → null; for a→b, b→c, c→d focusing `b` gives nodes {a,b,c} and edges {both touching b}; a self-loop edge on `b` is included in edges and adds no extra node.
  - `graph.page.test.ts` (rewrite the existing "a click without movement opens the entry, and so does Enter" test to the new behaviour): click on node `a` does NOT call `goto`, shows the focus bar containing "Mira" and a sentence for the edge, and gives node `b`'s group no `dim` class but a third unrelated node (use a fixture with a third node `c` connected only to `b`, so `c` is not adjacent to `a`) the `dim` class; Enter on a node calls `goto('/world?entry=a')`; double-click calls it too; "Open entry" in the focus bar calls it; "Clear focus" removes the bar and all `dim` classes; clicking the background clears focus (dispatch pointerdown+pointerup on `.viewport`); Space on a node focuses; unticking the focused entry's type clears focus (bar disappears); a drag does not focus or open; with no focus no edge label text is visible (assert the `.elabel` elements carry the hidden state your implementation uses, e.g. class or `display:none` via a root class — assert on the class); with focus the focused edges' labels are visible.
- [ ] **Step 2:** Run both test files — expect FAIL on the new tests.
- [ ] **Step 3:** Implement `focusSets` and the page changes above. Keep the `styles` in the page's `<style>` block; use existing CSS variables only.
- [ ] **Step 4:** Run both test files, then `pnpm test` and `pnpm check` — expect PASS.
- [ ] **Step 5: Commit** — `feat(graph): focus mode shows an entry's connections and dims the rest`.

---

### Task 4: Docs

**Files:**
- Modify: `CHANGELOG.md`, `README.md` (the Connections/graph feature text, wherever it already describes clicking an entry)

- [ ] **Step 1:** Add a CHANGELOG entry (same style and section as the earlier parts): tidier graph layout with "Group by type"; focus mode (click or Space focuses, Enter or double-click opens); relationship names shown only for the focused entry. State plainly that this was verified by automated tests only and the visual result has not been checked in a real window.
- [ ] **Step 2:** Update the README sentence(s) that say clicking an entry in the graph opens it.
- [ ] **Step 3:** `pnpm test` and `pnpm check` still clean; **Commit** — `docs: graph cleanup changelog and readme`.
