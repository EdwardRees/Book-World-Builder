# Graph portraits and pin undo — design

Approved by the user in conversation (2026-12-12).

## Intent
On the Connections graph, show who is connected to whom by drawing each entry's portrait instead of the plain coloured shape, and let a writer get their hand-placed layout back after pressing "Release pins".

## Goals
- A node whose entry has a portrait (`profile_asset_id`) shows it, clipped to the node's existing shape, with the type-coloured outline kept so type stays readable.
- Nodes without a portrait look exactly as today.
- After "Release pins", an "Undo release" button (and Ctrl/Cmd+Z) puts the previous pins back and saves them.

## Non-goals
Undoing individual drags; portraits in the List view; changing the layout algorithm; changing saved data.

## Approaches
1. **Chosen:** add `profile_asset_id` to the graph's node data (backend), load portraits lazily in the page like the Family page; undo = keep the released pins in memory until the next pin change.
2. Ask for confirmation before releasing: slower on every use. Rejected.
3. Full history of pin moves: more than asked. Rejected.

## Design
- Backend: `GraphNode` gains `profile_asset_id: Option<String>` (read in the same per-node query). TS `GraphNode.profile_asset_id?: string | null` (optional so fixtures still type-check). Nothing stored differently.
- Page: portraits fetched with `assetUrl` once per asset (as on the Family page); a failed load leaves the plain shape. Image clipped with a per-node `clipPath` of the node's shape path; outline path drawn on top. Dimming applies to the portrait too.
- Undo: `releasePins` keeps `{ world, pins }` in an `undoRelease` state. "Undo release" button appears in the toolbar next to Release pins while it is set; Ctrl/Cmd+Z (when focus is not in a text field) does the same. Undo restores `pins`, rebuilds the layout, saves via the layout saver, announces "Restored N pinned entries". Any new pin (drag/keyboard), a world change, or leaving the page clears it. If the save of the restore fails, show the existing save-failed error.

## Left to the builder
Exact clip/outline styling, image size within the node radius.
