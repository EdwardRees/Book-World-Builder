# Graph Portraits and Pin Undo Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task.

**Goal:** Portraits on graph nodes, and an undo for "Release pins".

**Architecture:** Backend adds an optional `profile_asset_id` to graph nodes. The graph page loads portrait URLs lazily and draws them clipped to each node's shape. `releasePins` remembers the released pins so an Undo button / Ctrl+Z restores and saves them.

**Tech Stack:** Rust (`src-tauri/src/commands/relationships.rs`), Svelte 5 (`src/routes/graph/+page.svelte`), vitest.

**Spec:** `docs/superpowers/specs/2026-12-12-graph-portraits-pin-undo-design.md`

## Global Constraints
- `GraphNode` (Rust) gains `pub profile_asset_id: Option<String>` (serialised `profile_asset_id`); TS `GraphNode.profile_asset_id?: string | null`.
- Nodes without a portrait render exactly as today. Image failure falls back to the plain shape. Type-coloured outline stays on portrait nodes.
- Use `assetUrl` from `$lib/assets` (as `src/routes/family/+page.svelte` does).
- Undo state is memory-only, cleared by any new pin, world change or page leave. Undo restores pins, rebuilds the layout, saves via the existing `saver`, announces "Restored N pinned entries" (singular/plural like the release text).
- Ctrl/Cmd+Z triggers undo only when an undo is available and focus is not in an input/textarea/contenteditable.
- Nothing else in graph layout or saved data changes. The browser build needs `src-tauri/web-tests/build.sh web` before checking.

## Review Focus
- Entry whose portrait asset is missing/deleted: plain shape, no broken-image icon, no error banner.
- Release, then undo, then reload: pins persisted again.
- Release, then drag a node, then Ctrl+Z: no undo (cleared), page's own text-field undo untouched.
- World switch between release and undo: undo unavailable.
- Dimmed (not focused) portrait nodes are dimmed; keyboard focus/labels unchanged.

### Task 1: Backend portrait id on graph nodes
**Files:** Modify `src-tauri/src/commands/relationships.rs` (GraphNode, graph query ~line 559), `src/lib/types.ts:227`; tests in the same Rust file's test module.
**Produces:** `GraphNode.profile_asset_id`.
- [ ] Failing Rust test: an entry with a `profile_asset_id` set appears in the graph with that id; one without has `None`.
- [ ] Select `name, type, profile_asset_id` in the node query; fix every `GraphNode { .. }` construction.
- [ ] TS type optional field. Run `cargo test`, `pnpm check`.
- [ ] Commit.

### Task 2: Portraits on the graph page
**Files:** Modify `src/routes/graph/+page.svelte`; test `src/routes/graph/graph.page.test.ts`.
**Consumes:** Task 1 field.
- [ ] Tests: a node with `profile_asset_id` renders an `<image>` clipped to its shape once `assetUrl` resolves; node without one renders none; a rejecting `assetUrl` leaves no `<image>`; dimmed node's portrait is dimmed.
- [ ] Load URLs in an `$effect` (once per asset id, like Family); render `<clipPath id="clip-{n.id}">` with the node's `shapePath`, `<image>` sized to the node's bounding square with `preserveAspectRatio="xMidYMid slice"`, then the outline path on top; unique ids per node.
- [ ] `pnpm check`, full `pnpm test`, commit.

### Task 3: Undo for Release pins
**Files:** Modify `src/routes/graph/+page.svelte` (`releasePins`, toolbar, key handler); test `graph.page.test.ts`.
- [ ] Tests: after Release, "Undo release" appears; clicking restores pins (button label "Release pins (N)" returns, `saveViewLayout` called with the old positions); Ctrl+Z does the same; a subsequent drag/keyboard move hides it; a world change hides it; Ctrl+Z inside the search/filter input does not undo; announcement text.
- [ ] Implement `undoRelease = $state<{ world: string; pins: Map<string, Pos> } | null>`; `releasePins` sets it after clearing (only when pins existed); `pinNode` clears it; a world-change effect clears it; `undoReleasePins()` restores `pins`, `buildLayout(graph, false)` honouring pins, calls `saver.set` for each pin then `flushSave()`, announces.
- [ ] `pnpm check`, full `pnpm test`, commit.
