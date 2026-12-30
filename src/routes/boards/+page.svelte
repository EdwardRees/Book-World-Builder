<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { page } from '$app/state';
  import { data } from '$lib/data';
  import { assetUrl, pickAndImport } from '$lib/assets';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import BoardCanvas from '$lib/components/BoardCanvas.svelte';
  import BoardInspector from '$lib/components/BoardInspector.svelte';
  import BoardList from '$lib/components/BoardList.svelte';
  import BoardMultiInspector from '$lib/components/BoardMultiInspector.svelte';
  import EntryPicker from '$lib/components/EntryPicker.svelte';
  import { createMoveQueue, debounced, directionOf, directionSentence, fitView, itemTitle, nextFront, placeNew, viewOf, zoomAt } from '$lib/boards';
  import type { Debounced, View } from '$lib/boards';
  import { sizeSentence } from '$lib/boardResize';
  import type { Box } from '$lib/boardResize';
  import { DEFAULT_SNAP, MAX_GRID, MIN_GRID, parseSnap } from '$lib/boardSnap';
  import type { SnapSettings } from '$lib/boardSnap';
  import { createHistory, invert, isNoop } from '$lib/boardHistory';
  import type { BoardCommand, GeoBox, ItemPatch } from '$lib/boardHistory';
  import { allIds, countItems, pruneSelection, sameIds, selectionBounds } from '$lib/boardSelection';
  import { moveSentence } from '$lib/viewLayout';
  import type { BoardColor, BoardDetail, BoardItem, BoardItemInput, BoardItemRestore, BoardItemUpdate, BoardLink, BoardSummary, EntrySummary, LayerOp, LinkDirection } from '$lib/types';

  const worldId = $derived(manuscript.book?.world_id ?? null);

  let boards = $state<BoardSummary[]>([]);
  let entries = $state<EntrySummary[]>([]);
  let detail = $state<BoardDetail | null>(null);
  let selectedIds = $state<string[]>([]);
  let view = $state<View>({ zoom: 1, cx: 0, cy: 0 });
  let mode = $state<'canvas' | 'list'>('canvas');
  let imageUrls = $state<Record<string, string>>({});
  let error = $state<string | null>(null);
  let status = $state('');
  let loading = $state(false);
  let newName = $state('');
  let renameValue = $state('');
  let confirmBoardDelete = $state(false);
  let confirmItemDelete = $state(false);
  let stageW = $state(800);
  let stageH = $state(600);
  /** Images keep their proportions when resized; Shift locks any item while dragging a handle. */
  let lockImages = $state(true);
  /** Dragging empty canvas draws a selection rectangle instead of panning. */
  let dragSelects = $state(false);

  const board = $derived(detail?.board ?? null);
  const selectedSet = $derived(new Set(selectedIds));
  const selectedItems = $derived(detail?.items.filter((i) => selectedSet.has(i.id)) ?? []);
  /** The item shown in the single-item panel (exactly one selected). */
  const selected = $derived(selectedItems.length === 1 ? selectedItems[0] : null);
  const say = (m: string) => { status = m; };
  const isPinned = (id: string) => !!detail?.items.find((i) => i.id === id)?.pinned;
  const pinnedWere = (n: number) => `${n} pinned ${n === 1 ? 'item was' : 'items were'}`;
  /** Pinned items stay where they are: a keyboard move or resize that asked for some says so. */
  const onpinned = (ids: string[], what: 'move' | 'resize') => say(`${pinnedWere(ids.length)} left in place. Unpin ${ids.length === 1 ? 'it' : 'them'} to ${what}.`);

  async function run<T>(fn: () => Promise<T>): Promise<T | undefined> {
    try {
      const r = await fn();
      error = null;
      return r;
    } catch (e) {
      error = String(e);
      return undefined;
    }
  }

  // ---- saving: positions and edits are applied locally at once and sent after a pause ----
  let boardId: string | null = null;
  const saveFailed = (e: unknown) => { error = `Some changes could not be saved (they will be retried): ${e}`; };
  const patches = new Map<string, BoardItemUpdate>();
  /** Sends the waiting unpins now: a pinned item on the server refuses to move, so an unpin must land before a move that follows it. */
  async function flushUnpins() {
    const unpins = [...patches.entries()].filter(([, p]) => p.pinned === false);
    for (const [id, patch] of unpins) {
      patches.delete(id);
      try {
        await data.updateBoardItem(id, patch);
      } catch (e) {
        patches.set(id, { ...patch, ...patches.get(id) });
        throw e;
      }
    }
  }
  const moves = createMoveQueue(async (m) => {
    if (!boardId) return;
    await flushUnpins();
    const skipped = (await data.moveBoardItems(boardId, m)) ?? [];
    if (skipped.length) void resyncItems(skipped);
  }, 400, saveFailed);
  /** Items the server would not move (pinned there): show them as the server has them, and say so. */
  async function resyncItems(ids: string[]) {
    const id = boardId;
    if (!id) return;
    const fresh = await run(() => data.getBoard(id));
    if (!fresh || !detail || boardId !== id) return;
    const byId = new Map(fresh.items.map((i) => [i.id, i]));
    patchLocalMany(new Map(ids.flatMap((i) => { const f = byId.get(i); return f ? [[i, { x: f.x, y: f.y, width: f.width, height: f.height, pinned: f.pinned }] as const] : []; })));
    error = `${pinnedWere(ids.length)} left in place because they are pinned.`;
  }
  /** Drops the edits still waiting for an item that is about to be deleted, except a pin change, which the delete depends on. */
  function dropEdits(id: string) {
    moves.forget(id);
    const p = patches.get(id);
    if (p && 'pinned' in p) patches.set(id, { pinned: p.pinned });
    else patches.delete(id);
  }
  const patchSaver = debounced(async () => {
    const batch = [...patches.entries()];
    patches.clear();
    for (const [id, patch] of batch) {
      try {
        await data.updateBoardItem(id, patch);
      } catch (e) {
        patches.set(id, { ...patch, ...patches.get(id) }); // keep it for the next try
        throw e;
      }
    }
  }, 500, saveFailed);
  const viewSaver = debounced(async (id: string, v: View) => { await data.updateBoard(id, { view_cx: v.cx, view_cy: v.cy, view_zoom: v.zoom }); }, 800, saveFailed);

  async function flushAll() {
    try {
      await moves.flush();
      await patchSaver.flush();
      await viewSaver.flush();
    } catch (e) {
      saveFailed(e);
    }
  }
  onMount(() => {
    window.addEventListener('beforeunload', flushAll);
    window.addEventListener('blur', flushAll);
    return () => { window.removeEventListener('beforeunload', flushAll); window.removeEventListener('blur', flushAll); };
  });
  onDestroy(() => { void flushAll(); });

  // Save the view (pan and zoom) once the person stops moving it.
  $effect(() => {
    const v = { zoom: view.zoom, cx: view.cx, cy: view.cy };
    const id = untrack(() => boardId);
    if (id && untrack(() => loaded)) viewSaver.call(id, v);
  });
  let loaded = false;

  /** Local copy of the items after changing some of them (one pass, so a group move is cheap). */
  function patchLocalMany(changes: Map<string, Partial<BoardItem>>) {
    if (!detail || !changes.size) return;
    detail = { ...detail, items: detail.items.map((i) => { const c = changes.get(i.id); return c ? { ...i, ...c } : i; }) };
  }
  const patchLocal = (id: string, patch: Partial<BoardItem>) => patchLocalMany(new Map([[id, patch]]));

  // ---- snapping (remembered in the app settings; a read or write that fails is ignored) ----
  const SNAP_SETTING = 'boards.snap';
  let snap = $state<SnapSettings>(DEFAULT_SNAP);
  function changeSnap(patch: Partial<SnapSettings>) {
    snap = parseSnap({ ...snap, ...patch });
    data.setSetting(SNAP_SETTING, JSON.stringify(snap)).catch(() => {});
  }
  onMount(() => {
    data.getSetting(SNAP_SETTING).then((v) => { if (v) snap = parseSnap(JSON.parse(v)); }).catch(() => {});
  });

  // ---- selection ----
  let selectionNote: Debounced<[]> | null = null;
  /** The live-region message for the selection: only when it is a group or stops being one (a single focus is announced by the item itself). */
  function announceSelection(before: string[], after: string[]) {
    if (after.length < 2 && before.length < 2) return;
    selectionNote?.cancel();
    selectionNote = debounced(() => say(after.length > 1 ? `${countItems(after.length)} selected.` : after.length === 1 ? '1 item selected.' : 'Selection cleared.'), 250);
    selectionNote.call();
  }
  function setSelection(ids: string[]) {
    if (sameIds(ids, selectedIds)) return;
    announceSelection(selectedIds, ids);
    selectedIds = ids;
    confirmItemDelete = false;
  }
  const selectAll = () => { if (detail) setSelection(allIds(detail.items)); };

  // ---- undo and redo (per open board, in memory) ----
  const history = createHistory();
  let canUndo = $state(false);
  let canRedo = $state(false);
  let undoLabel = $state<string | null>(null);
  let redoLabel = $state<string | null>(null);
  let undoBusy = false;
  let sealTimer: ReturnType<typeof setTimeout> | null = null;
  const syncHistory = () => { canUndo = history.canUndo(); canRedo = history.canRedo(); undoLabel = history.undoLabel(); redoLabel = history.redoLabel(); };
  /** After a pause in nudging or typing, the next change is a new undo step. */
  function sealSoon(ms = 800) {
    if (sealTimer) clearTimeout(sealTimer);
    sealTimer = setTimeout(() => { sealTimer = null; history.seal(); }, ms);
  }
  function record(cmd: BoardCommand, opts: { coalesce?: boolean } = {}) {
    if (isNoop(cmd)) return;
    history.push(cmd, opts);
    syncHistory();
  }
  function clearHistory() {
    if (sealTimer) clearTimeout(sealTimer);
    sealTimer = null;
    history.clear();
    syncHistory();
  }
  onDestroy(() => { if (sealTimer) clearTimeout(sealTimer); });

  // ---- geometry: moving and resizing ----
  const geoFor = (ids: string[]): GeoBox[] => {
    const byId = new Map(detail?.items.map((i) => [i.id, i]));
    return ids.flatMap((id) => { const i = byId.get(id); return i ? [{ id, x: i.x, y: i.y, width: i.width, height: i.height }] : []; });
  };

  /**
   * Puts items at these positions and sizes: shown at once and sent after a pause. A resize goes out with the position
   * batch; the size fields (`sizeViaPatch`) send a changed size as an edit instead.
   */
  function setGeometry(allBoxes: GeoBox[], sizeViaPatch = false) {
    if (!detail) return;
    const boxes = allBoxes.filter((b) => !isPinned(b.id)); // a pinned item never moves, whatever asked (undo included)
    const cur = new Map(detail.items.map((i) => [i.id, i]));
    patchLocalMany(new Map(boxes.map((b) => [b.id, { x: b.x, y: b.y, width: b.width, height: b.height }])));
    for (const b of boxes) {
      const c = cur.get(b.id);
      if (!c) continue;
      const sized = b.width !== c.width || b.height !== c.height;
      if (sizeViaPatch) {
        if (b.x !== c.x || b.y !== c.y) moves.set(b.id, b.x, b.y);
        if (sized) {
          patches.set(b.id, { ...patches.get(b.id), ...(b.width !== c.width ? { width: b.width } : {}), ...(b.height !== c.height ? { height: b.height } : {}) });
          patchSaver.call();
        }
      } else if (sized) moves.set(b.id, b.x, b.y, b.width, b.height);
      else moves.set(b.id, b.x, b.y);
    }
  }

  /** Records a geometry change as an undo step (a drag, a nudge run or a resize is one step). */
  function recordGeometry(before: GeoBox[], after: GeoBox[], via: 'pointer' | 'key' | 'form', commit: boolean) {
    if (!before.length) return;
    const resized = after.some((a, i) => a.width !== before[i].width || a.height !== before[i].height);
    const first = detail?.items.find((i) => i.id === after[0].id);
    const subject = after.length === 1 ? (first ? itemTitle(first) : 'item') : countItems(after.length);
    record({ type: 'geometry', label: `${resized ? 'Resize' : 'Move'} ${subject}`, before, after }, { coalesce: via !== 'form' });
    if (via === 'form' || commit) history.seal();
    else if (via === 'key') sealSoon();
  }

  function onmove(asked: { id: string; x: number; y: number }[], commit: boolean, via: 'pointer' | 'key' | 'form') {
    const list = asked.filter((m) => !isPinned(m.id));
    if (!detail || !list.length) return;
    const before = geoFor(list.map((m) => m.id));
    const after = before.map((b) => { const m = list.find((x) => x.id === b.id)!; return { ...b, x: m.x, y: m.y }; });
    setGeometry(after);
    recordGeometry(before, after, via, commit);
    if (commit) void flushAll();
    if (via === 'form' || (via === 'pointer' && !commit)) return;
    if (list.length === 1) {
      const it = detail.items.find((i) => i.id === list[0].id);
      if (it) say(moveSentence(itemTitle(it), list[0].x, list[0].y));
    } else {
      const b = selectionBounds(detail.items, list.map((m) => m.id));
      say(`${countItems(list.length)} moved${b ? ` to ${Math.round(b.x)}, ${Math.round(b.y)}` : ''}`);
    }
  }

  /** A resize (handle drag or Alt+arrow): applied at once, sent with the position batch after a pause. */
  function onresize(id: string, box: Box, commit: boolean, via: 'pointer' | 'key') {
    if (isPinned(id)) return;
    const before = geoFor([id]);
    if (!before.length) return;
    const after = [{ id, ...box }];
    setGeometry(after);
    recordGeometry(before, after, via, commit);
    if (commit) void flushAll();
    if (commit || via === 'key') {
      const it = detail?.items.find((i) => i.id === id);
      if (it) say(sizeSentence(itemTitle(it), box));
    }
  }

  // ---- edits: text, colour, stacking ----
  type EditPatch = Omit<ItemPatch, 'id'>;
  /** Applies edits to items without recording them (also what undo and redo use). */
  function applyPatches(list: ItemPatch[]) {
    patchLocalMany(new Map(list.map(({ id, ...p }) => [id, p as Partial<BoardItem>])));
    for (const { id, ...p } of list) patches.set(id, { ...patches.get(id), ...p });
    patchSaver.call();
  }
  /** Edits to one or more items, applied at once, sent after a pause, and recorded as one undo step. */
  function patchItems(ids: string[], patch: EditPatch, label: string) {
    if (!detail || !ids.length || !Object.keys(patch).length) return;
    const keys = Object.keys(patch) as (keyof EditPatch)[];
    const mine = detail.items.filter((i) => ids.includes(i.id));
    const before = mine.map((i) => ({ id: i.id, ...Object.fromEntries(keys.map((k) => [k, i[k]])) }) as ItemPatch);
    const after = mine.map((i) => ({ id: i.id, ...patch }) as ItemPatch);
    applyPatches(after);
    const typing = 'text' in patch;
    record({ type: 'patch', label, before, after }, { coalesce: typing });
    if (typing) sealSoon(1000); else history.seal();
  }

  function onupdate(patch: BoardItemUpdate) {
    if (!selected) return;
    const id = selected.id;
    const { x, y, width, height, ...rest } = patch;
    if (selected.pinned && (x !== undefined || y !== undefined || width !== undefined || height !== undefined)) { say('This item is pinned. Unpin it to move or resize it.'); return; }
    if (x !== undefined || y !== undefined || width !== undefined || height !== undefined) {
      const before = geoFor([id]);
      const after = before.map((b) => ({ ...b, x: x ?? b.x, y: y ?? b.y, width: width ?? b.width, height: height ?? b.height }));
      setGeometry(after, true);
      recordGeometry(before, after, 'form', true);
    }
    const text = 'text' in rest, color = 'color' in rest, z = 'z' in rest;
    if (text || color || z) patchItems([id], rest as EditPatch, text ? 'Edit text' : color ? 'Colour' : 'Bring to front');
  }

  function setColor(color: BoardColor | null) {
    patchItems(selectedIds, { color }, 'Colour');
    say(color ? `Colour set to ${color} for ${countItems(selectedIds.length)}.` : `Colour reset for ${countItems(selectedIds.length)}.`);
  }

  // ---- boards ----
  async function refreshBoards() {
    const w = worldId;
    if (!w) return;
    const [b, e] = await Promise.all([data.listBoards(w), data.listEntries(w)]);
    if (worldId !== w) return;
    boards = b;
    entries = e;
  }
  // Another world: the open board belongs to the old one, so it closes (its pending saves still go out).
  let boardsWorld: string | null = null;
  $effect(() => {
    const w = worldId;
    if (!w) return;
    untrack(() => {
      if (boardsWorld && boardsWorld !== w) {
        void flushAll();
        loadToken++;
        detail = null; boardId = null; selectedIds = []; confirmBoardDelete = false; loaded = false; loading = false;
        clearHistory();
      }
      boardsWorld = w;
      void run(refreshBoards);
    });
  });

  async function loadImages(items: BoardItem[]) {
    for (const i of items) {
      if (i.asset_id && !imageUrls[i.asset_id]) {
        const id = i.asset_id;
        assetUrl(id).then((u) => { imageUrls = { ...imageUrls, [id]: u }; }, () => {});
      }
    }
  }

  let loadToken = 0;
  async function openBoard(id: string) {
    await flushAll();
    const token = ++loadToken;
    loading = true;
    loaded = false;
    try {
      const d = await data.getBoard(id);
      if (token !== loadToken) return;
      boardId = id;
      detail = d;
      selectedIds = [];
      clearHistory();
      confirmItemDelete = false;
      confirmBoardDelete = false;
      renameValue = d.board.name;
      const fresh = d.board.view_cx === 0 && d.board.view_cy === 0 && d.board.view_zoom === 1;
      view = fresh && d.items.length ? fitView(d.items, { width: stageW, height: stageH }) : viewOf(d.board);
      void loadImages(d.items);
      error = null;
      say(`Opened board ${d.board.name}, ${d.items.length} ${d.items.length === 1 ? 'item' : 'items'}.`);
      await tick();
      loaded = true;
    } catch (e) {
      if (token === loadToken) error = String(e);
    } finally {
      if (token === loadToken) loading = false;
    }
  }

  let appliedLink = '';
  $effect(() => {
    const id = page.url.searchParams.get('board');
    if (id && id !== appliedLink) { appliedLink = id; void openBoard(id); }
  });

  async function createBoard() {
    if (!worldId || !newName.trim()) return;
    const b = await run(() => data.createBoard(worldId!, newName));
    if (!b) return;
    newName = '';
    await run(refreshBoards);
    await openBoard(b.id);
  }
  async function renameBoard() {
    if (!board || !renameValue.trim() || renameValue.trim() === board.name) return;
    const r = await run(() => data.updateBoard(board.id, { name: renameValue }));
    if (!r) return;
    detail = detail && { ...detail, board: r };
    await run(refreshBoards);
    say(`Renamed to ${r.name}.`);
  }
  async function deleteBoard() {
    if (!board) return;
    const name = board.name;
    moves.cancel(); patchSaver.cancel(); viewSaver.cancel();
    if (await run(() => data.deleteBoard(board!.id)) === undefined && error) return;
    detail = null; boardId = null; selectedIds = []; confirmBoardDelete = false; loaded = false;
    clearHistory();
    await run(refreshBoards);
    say(`Deleted board ${name}.`);
  }

  // ---- items ----
  async function addItem(input: Omit<BoardItemInput, 'x' | 'y'>) {
    if (!detail) return;
    const [x, y] = placeNew(view, input.kind, detail.items.length);
    const it = await run(() => data.createBoardItem(detail!.board.id, { ...input, x, y }));
    if (!it || !detail) return;
    detail = { ...detail, items: [...detail.items, it] };
    void loadImages([it]);
    setSelection([it.id]);
    record({ type: 'add', label: `Add ${it.kind === 'entry' ? `card for ${it.entry_name}` : it.kind}`, items: [it], links: [] });
    say(`Added ${it.kind === 'entry' ? `card for ${it.entry_name}` : it.kind}.`);
    void run(refreshBoards);
    await tick();
    document.querySelector<HTMLElement>(`[data-item="${it.id}"]`)?.focus();
  }
  const addNote = () => addItem({ kind: 'note' });
  async function addEntry(id: string | null) {
    if (!id || !detail) return;
    const existing = detail.items.find((i) => i.entry_id === id);
    if (existing) { setSelection([existing.id]); say(`${existing.entry_name} is already on this board and is now selected.`); return; }
    await addItem({ kind: 'entry', entry_id: id });
  }
  async function addImage() {
    if (!worldId) return;
    const a = await run(() => pickAndImport(worldId!));
    if (a) await addItem({ kind: 'image', asset_id: a.id });
  }

  const LAYER_LABEL: Record<LayerOp, string> = { front: 'Bring to front', back: 'Send to back', forward: 'Bring forward', backward: 'Send backward' };
  /** Restacks items (the server renumbers every item's z); one undo step restores the old z of the items that changed. */
  async function doLayer(ids: string[], op: LayerOp) {
    if (!detail || !boardId || !ids.length) return;
    await flushAll(); // pending edits go out first, so the server orders the board as it is shown
    const was = new Map(detail.items.map((i) => [i.id, i.z]));
    const changed = await run(() => data.reorderBoardItems(boardId!, ids, op));
    if (!changed || !detail) return;
    if (!changed.length) { say(`That is already ${op === 'front' || op === 'forward' ? 'in front' : 'at the back'}.`); return; }
    const after = changed.map((c) => ({ id: c.id, z: c.z }));
    patchLocalMany(new Map(after.map(({ id, z }) => [id, { z }])));
    record({ type: 'patch', label: LAYER_LABEL[op], before: changed.map((c) => ({ id: c.id, z: was.get(c.id)! })), after });
    history.seal();
    say(`${LAYER_LABEL[op]}: ${ids.length === 1 ? 'item' : countItems(ids.length)}.`);
  }
  /** Layer changes run one at a time, in the order asked, so quick repeated key presses cannot overtake each other. */
  let layering: Promise<void> = Promise.resolve();
  const layer = (ids: string[], op: LayerOp) => (layering = layering.then(() => doLayer(ids, op)));
  function setPinned(ids: string[], pinned: boolean) {
    const mine = detail?.items.filter((i) => ids.includes(i.id)) ?? [];
    if (!mine.length) return;
    const what = mine.length === 1 ? itemTitle(mine[0]) : countItems(mine.length);
    patchItems(mine.map((i) => i.id), { pinned }, `${pinned ? 'Pin' : 'Unpin'} ${what}`);
    say(`${pinned ? 'Pinned' : 'Unpinned'} ${mine.length === 1 ? 'item' : countItems(mine.length)}.`);
  }

  async function requestDelete(asked: string[]) {
    const ids = asked.filter((id) => !isPinned(id));
    if (!ids.length) { say("Pinned items can't be deleted. Unpin them first."); return; }
    const left = asked.length - ids.length;
    setSelection(ids);
    if (left) say(`${pinnedWere(left)} left out. Unpin ${left === 1 ? 'it' : 'them'} to delete ${left === 1 ? 'it' : 'them'}.`);
    confirmItemDelete = true;
    await tick();
    document.querySelector<HTMLElement>('.inspector .danger button')?.focus();
  }
  async function confirmDelete() {
    if (!detail || !selectedItems.length) return;
    const gone = selectedItems.filter((i) => !i.pinned);
    if (!gone.length) { confirmItemDelete = false; say("Pinned items can't be deleted. Unpin them first."); return; }
    const ids = gone.map((i) => i.id);
    for (const id of ids) dropEdits(id);
    await flushAll();
    const r = ids.length === 1 ? await run(() => data.deleteBoardItem(ids[0])) : await run(() => data.deleteBoardItems(detail!.board.id, ids));
    if (r === undefined && error) return;
    const set = new Set(ids);
    const goneLinks = detail.links.filter((l) => set.has(l.from_item_id) || set.has(l.to_item_id));
    detail = {
      ...detail,
      items: detail.items.filter((i) => !set.has(i.id)),
      links: detail.links.filter((l) => !set.has(l.from_item_id) && !set.has(l.to_item_id))
    };
    selectedIds = [];
    confirmItemDelete = false;
    const what = gone.length === 1 ? itemTitle(gone[0]) : countItems(gone.length);
    record({ type: 'remove', label: `Delete ${what}`, items: gone, links: goneLinks });
    say(`Deleted ${what}.`);
    void run(refreshBoards);
    await tick();
    (document.querySelector('.viewport') as HTMLElement | null)?.focus();
  }

  async function connect(toId: string, label: string | null, direction: LinkDirection = 'none') {
    if (!detail || !selected) return;
    const from = selected;
    const l = await run(() => (direction === 'none' ? data.createBoardLink(detail!.board.id, from.id, toId, label) : data.createBoardLink(detail!.board.id, from.id, toId, label, direction)));
    if (!l || !detail) return;
    detail = { ...detail, links: [...detail.links, l] };
    const to = detail.items.find((i) => i.id === toId);
    record({ type: 'add', label: 'Connect', items: [], links: [l] });
    say(`Connected ${itemTitle(from)} to ${to ? itemTitle(to) : 'item'}.`);
    void run(refreshBoards);
  }
  async function disconnect(linkId: string) {
    if (!detail) return;
    const gone = detail.links.find((l) => l.id === linkId);
    if (await run(() => data.deleteBoardLink(linkId)) === undefined && error) return;
    detail = { ...detail, links: detail.links.filter((l) => l.id !== linkId) };
    if (gone) record({ type: 'remove', label: 'Remove connection', items: [], links: [gone] });
    say('Connection removed.');
    void run(refreshBoards);
  }
  async function relabel(linkId: string, label: string | null) {
    const was = detail?.links.find((x) => x.id === linkId);
    const l = await run(() => data.updateBoardLink(linkId, label));
    if (l && detail) detail = { ...detail, links: detail.links.map((x) => (x.id === linkId ? l : x)) };
    if (l && was) record({ type: 'linkpatch', label: 'Edit connection label', before: { id: linkId, label: was.label }, after: { id: linkId, label: l.label } });
  }
  async function setDirection(linkId: string, direction: LinkDirection) {
    const was = detail?.links.find((x) => x.id === linkId);
    if (!was || directionOf(was) === direction) return;
    const l = await run(() => data.setBoardLinkDirection(linkId, direction));
    if (!l || !detail) return;
    detail = { ...detail, links: detail.links.map((x) => (x.id === linkId ? l : x)) };
    record({ type: 'linkpatch', label: 'Change arrowheads', before: { id: linkId, direction: directionOf(was) }, after: { id: linkId, direction: l.direction } });
    const name = (id: string) => { const i = detail?.items.find((x) => x.id === id); return i ? itemTitle(i) : 'item'; };
    say(`${directionSentence(l.direction, name(l.from_item_id), name(l.to_item_id))} between ${name(l.from_item_id)} and ${name(l.to_item_id)}.`);
    void run(refreshBoards);
  }

  // ---- applying an undo step or its inverse ----
  const asRestore = (i: BoardItem): BoardItemRestore => ({
    id: i.id, kind: i.kind, x: i.x, y: i.y, width: i.width, height: i.height, z: i.z, pinned: i.pinned, text: i.text, color: i.color, entry_id: i.entry_id, asset_id: i.asset_id
  });

  /** Applies a command as it is written (undo applies the inverse). Returns false, with the error shown, when it could not be done. */
  let stepNote = '';
  async function applyCommand(c: BoardCommand): Promise<boolean> {
    if (!detail || !boardId) return false;
    switch (c.type) {
      case 'geometry': {
        const stuck = c.after.filter((b) => isPinned(b.id));
        setGeometry(c.after);
        if (stuck.length) stepNote = `${pinnedWere(stuck.length)} left in place.`;
        return true;
      }
      case 'patch':
        applyPatches(c.after);
        return true;
      case 'linkpatch': {
        let l: BoardLink | undefined;
        if ('label' in c.after) l = await run(() => data.updateBoardLink(c.after.id, c.after.label ?? null));
        if (c.after.direction !== undefined && (l !== undefined || !('label' in c.after))) l = await run(() => data.setBoardLinkDirection(c.after.id, c.after.direction!));
        if (!l || !detail) return false;
        const done = l;
        detail = { ...detail, links: detail.links.map((x) => (x.id === done.id ? done : x)) };
        return true;
      }
      case 'add': {
        await flushAll();
        const back = await run(() => data.restoreBoardItems(boardId!, c.items.map(asRestore), c.links.map((l) => ({ id: l.id, from_item_id: l.from_item_id, to_item_id: l.to_item_id, label: l.label, direction: l.direction }))));
        if (!back || !detail) return false;
        const ids = new Set([...back.items.map((i) => i.id)]), lids = new Set(back.links.map((l) => l.id));
        detail = { ...detail, items: [...detail.items.filter((i) => !ids.has(i.id)), ...back.items], links: [...detail.links.filter((l) => !lids.has(l.id)), ...back.links] };
        void loadImages(back.items);
        return true;
      }
      case 'remove': {
        for (const i of c.items) dropEdits(i.id);
        await flushAll();
        const ids = c.items.map((i) => i.id);
        const set = new Set(ids);
        let ok = true;
        let kept: string[] = [];
        if (ids.length === 1) ok = (await run(() => data.deleteBoardItem(ids[0]))) !== undefined || !error;
        else if (ids.length > 1) {
          const r = await run(() => data.deleteBoardItems(boardId!, ids));
          ok = r !== undefined || !error;
          kept = r ?? [];
        }
        if (!ok) return false;
        if (kept.length && detail) {
          // Pinned since: the server kept them, so they stay on the board; the rest are gone.
          const gone = new Set(ids.filter((id) => !kept.includes(id)));
          detail = { ...detail, items: detail.items.filter((i) => !gone.has(i.id)), links: detail.links.filter((l) => !gone.has(l.from_item_id) && !gone.has(l.to_item_id)) };
          error = `${pinnedWere(kept.length)} left on the board because they are pinned.`;
          confirmItemDelete = false;
          return true; // the rest is done; retrying would only ask for rows that are already gone
        }
        for (const l of c.links) {
          if (set.has(l.from_item_id) || set.has(l.to_item_id)) continue; // went with its item
          if (await run(() => data.deleteBoardLink(l.id)) === undefined && error) return false;
        }
        if (!detail) return false;
        const lids = new Set(c.links.map((l) => l.id));
        detail = { ...detail, items: detail.items.filter((i) => !set.has(i.id)), links: detail.links.filter((l) => !lids.has(l.id) && !set.has(l.from_item_id) && !set.has(l.to_item_id)) };
        confirmItemDelete = false;
        return true;
      }
    }
  }

  async function stepHistory(direction: 'undo' | 'redo') {
    if (undoBusy || !detail) return;
    const cmd = direction === 'undo' ? history.undo() : history.redo();
    syncHistory();
    if (!cmd) { say(direction === 'undo' ? 'Nothing to undo.' : 'Nothing to redo.'); return; }
    undoBusy = true;
    stepNote = '';
    let ok = false;
    try {
      ok = await applyCommand(direction === 'undo' ? invert(cmd) : cmd);
    } finally {
      undoBusy = false;
    }
    if (!ok) {
      // Leave the step where it was so the person can try again (the error says why it failed).
      if (direction === 'undo') history.unundo(cmd); else history.unredo(cmd);
      syncHistory();
      return;
    }
    if (cmd.type === 'remove' || cmd.type === 'add') void run(refreshBoards);
    say(`${direction === 'undo' ? 'Undid' : 'Redid'}: ${cmd.label}.${stepNote ? ` ${stepNote}` : ''}`);
    stepNote = '';
  }
  const undo = () => stepHistory('undo');
  const redo = () => stepHistory('redo');

  // ---- view controls ----
  const zoomBy = (f: number) => { view = zoomAt(view, { width: stageW, height: stageH }, f); };
  const fit = () => { view = detail?.items.length ? fitView(detail.items, { width: stageW, height: stageH }) : { zoom: 1, cx: 0, cy: 0 }; };

  // Items that disappear (deleted, or removed by an undo) leave the selection.
  $effect(() => {
    const items = detail?.items;
    if (!items) return;
    const kept = pruneSelection(untrack(() => selectedIds), items);
    if (kept !== untrack(() => selectedIds)) selectedIds = kept;
  });

  // Fields with their own text undo and select-all; a checkbox, radio or button has none, so the board shortcuts work there.
  const inTextField = (t: EventTarget | null) =>
    t instanceof Element && !!t.closest('textarea, [contenteditable=""], [contenteditable="true"], input:not([type=checkbox]):not([type=radio]):not([type=button]):not([type=submit])');
  /** Ctrl/Cmd+Z undo, Shift+Ctrl/Cmd+Z and Ctrl+Y redo, Ctrl/Cmd+A select all (a text field keeps its own shortcuts). */
  function windowKey(ev: KeyboardEvent) {
    if (!detail || inTextField(ev.target) || !(ev.ctrlKey || ev.metaKey) || ev.altKey) return;
    if ((ev.code === 'BracketRight' || ev.code === 'BracketLeft') && selectedIds.length) {
      ev.preventDefault();
      const up = ev.code === 'BracketRight';
      void layer(selectedIds, ev.shiftKey ? (up ? 'front' : 'back') : up ? 'forward' : 'backward');
      return;
    }
    const k = ev.key.toLowerCase();
    if (k === 'z') { ev.preventDefault(); void (ev.shiftKey ? redo() : undo()); }
    else if (k === 'y' && !ev.shiftKey) { ev.preventDefault(); void redo(); }
    else if (k === 'a' && !ev.shiftKey && mode === 'canvas') { ev.preventDefault(); selectAll(); }
  }
  const linksOfSelection = $derived(detail ? detail.links.filter((l) => selectedSet.has(l.from_item_id) || selectedSet.has(l.to_item_id)).length : 0);
</script>

<svelte:window onkeydown={windowKey} />

<aside aria-label="Boards">
  <h2>Boards</h2>
  {#if boards.length === 0}<p class="hint">No boards yet.</p>{/if}
  <ul class="boards">
    {#each boards as b (b.id)}
      <li>
        <button type="button" class:active={b.id === board?.id} aria-current={b.id === board?.id ? 'true' : undefined} onclick={() => openBoard(b.id)}>
          <span class="bname">{b.name}</span>
          <span class="muted small">{b.item_count} {b.item_count === 1 ? 'item' : 'items'}, {b.link_count} {b.link_count === 1 ? 'connection' : 'connections'}</span>
        </button>
      </li>
    {/each}
  </ul>
  <form class="new" onsubmit={(e) => { e.preventDefault(); void createBoard(); }}>
    <label>New board name <input type="text" bind:value={newName} maxlength="200" /></label>
    <button type="submit" disabled={!newName.trim() || !worldId}>Create board</button>
  </form>
</aside>

<main>
  {#if error}<div class="err" role="alert">{error}</div>{/if}
  <p class="sr" aria-live="polite">{status}</p>
  {#if !detail}
    <div class="pad">
      <h1>Boards</h1>
      <p class="muted">{loading ? 'Opening…' : 'Boards are free-form canvases for sticky notes, entry cards and images, with connectors between them. Pick a board or create one.'}</p>
    </div>
  {:else}
    <div class="head">
      <h1>{detail.board.name}</h1>
      <form class="rename" onsubmit={(e) => { e.preventDefault(); void renameBoard(); }}>
        <label>Rename <input type="text" bind:value={renameValue} maxlength="200" /></label>
        <button type="submit" disabled={!renameValue.trim() || renameValue.trim() === detail.board.name}>Rename</button>
      </form>
      {#if confirmBoardDelete}
        <span role="alert">Delete this board, its items and connections? Entries and images are kept.</span>
        <button type="button" class="danger" onclick={deleteBoard}>Yes, delete board</button>
        <button type="button" onclick={() => (confirmBoardDelete = false)}>Cancel</button>
      {:else}
        <button type="button" onclick={() => (confirmBoardDelete = true)}>Delete board…</button>
      {/if}
    </div>

    <div class="toolbar">
      <div class="group" role="group" aria-label="Add to the board">
        <button type="button" onclick={addNote}>Add note</button>
        <button type="button" onclick={addImage}>Add image…</button>
        <EntryPicker label="Add entry card" {entries} value={null} placeholder="Choose an entry…" onchange={(id) => void addEntry(id)} />
      </div>
      <div class="group" role="group" aria-label="View">
        <button type="button" aria-pressed={mode === 'canvas'} onclick={() => (mode = 'canvas')}>Canvas</button>
        <button type="button" aria-pressed={mode === 'list'} onclick={() => (mode = 'list')}>List of items and connections</button>
      </div>
      <div class="group" role="group" aria-label="History">
        <button type="button" disabled={!canUndo} onclick={() => void undo()} aria-label={undoLabel ? `Undo ${undoLabel}` : 'Undo'} title={undoLabel ? `Undo ${undoLabel} (Ctrl/Cmd+Z)` : 'Nothing to undo'}>Undo</button>
        <button type="button" disabled={!canRedo} onclick={() => void redo()} aria-label={redoLabel ? `Redo ${redoLabel}` : 'Redo'} title={redoLabel ? `Redo ${redoLabel} (Shift+Ctrl/Cmd+Z or Ctrl+Y)` : 'Nothing to redo'}>Redo</button>
      </div>
      <div class="group" role="group" aria-label="Selection">
        <button type="button" onclick={selectAll} disabled={!detail.items.length}>Select all</button>
        {#if mode === 'canvas'}
          <button type="button" aria-pressed={dragSelects} onclick={() => (dragSelects = !dragSelects)} title="Drag on empty canvas to select what the rectangle touches (Shift+drag always does)">Drag to select</button>
        {/if}
      </div>
      {#if mode === 'canvas'}
        <div class="group snap" role="group" aria-label="Snapping">
          <label class="check"><input type="checkbox" checked={snap.guides} onchange={(e) => changeSnap({ guides: e.currentTarget.checked })} /> Alignment guides</label>
          <label class="check"><input type="checkbox" checked={snap.grid} onchange={(e) => changeSnap({ grid: e.currentTarget.checked })} /> Snap to grid</label>
          <label>Grid size <input type="number" class="grid-size" min={MIN_GRID} max={MAX_GRID} step="5" value={snap.gridSize}
                                   onchange={(e) => { changeSnap({ gridSize: Number(e.currentTarget.value) }); e.currentTarget.value = String(snap.gridSize); }} /></label>
        </div>
        <div class="group" role="group" aria-label="Zoom">
          <button type="button" onclick={() => zoomBy(1 / 1.25)} aria-label="Zoom out">−</button>
          <span class="zoom" aria-live="off">{Math.round(view.zoom * 100)}%</span>
          <button type="button" onclick={() => zoomBy(1.25)} aria-label="Zoom in">+</button>
          <button type="button" onclick={fit}>Fit all</button>
        </div>
      {/if}
    </div>

    <div class="stage" bind:clientWidth={stageW} bind:clientHeight={stageH}>
      {#if mode === 'canvas'}
        <BoardCanvas items={detail.items} links={detail.links} {selectedIds} {imageUrls} bind:view {lockImages} {dragSelects} {snap}
                     onselectset={setSelection} onmove={onmove} {onresize} {onpinned} ondelete={(ids) => void requestDelete(ids)} />
      {:else}
        <BoardList items={detail.items} links={detail.links} {selectedIds} onselectset={setSelection} ondisconnect={(id) => void disconnect(id)} />
      {/if}
    </div>
    <p class="hint">Drag to move items and to pan; drag a handle on the selected item to resize it (Shift keeps proportions). Dragging snaps to other items and, if you turn it on, to a grid; hold Alt to drag freely. Ctrl/Cmd+Z undoes and Shift+Ctrl/Cmd+Z (or Ctrl+Y) redoes. Shift-click or Ctrl/Cmd-click adds to the selection, Shift+drag on empty canvas draws a selection rectangle, and Ctrl/Cmd+A selects all. Keyboard: Tab moves between items, arrow keys move the selected items, Alt plus arrow keys resize the focused one (Shift for larger steps), Shift+Space starts adding items to the selection (Tab moves, Space adds or removes, Esc clears), Delete removes the selection. The list view and the panel on the right do everything without dragging.</p>
  {/if}
</main>

<aside class="inspector" aria-label="Selected item">
  {#if detail && selected}
    {#key selected.id}
      <BoardInspector item={selected} items={detail.items} links={detail.links} confirmDelete={confirmItemDelete}
                      {lockImages} onlockimages={(v) => (lockImages = v)} {onupdate} onlayer={(op) => void layer(selectedIds, op)} onpin={(v) => setPinned(selectedIds, v)} onconnect={(to, l, d) => void connect(to, l, d)} ondisconnect={(id) => void disconnect(id)}
                      onlabel={(id, l) => void relabel(id, l)} ondirection={(id, d) => void setDirection(id, d)} onrequestdelete={() => (confirmItemDelete = true)}
                      oncanceldelete={() => (confirmItemDelete = false)} onconfirmdelete={() => void confirmDelete()} />
    {/key}
  {:else if detail && selectedItems.length > 1}
    <BoardMultiInspector items={selectedItems} linkCount={linksOfSelection} confirmDelete={confirmItemDelete}
                         oncolor={setColor} onlayer={(op) => void layer(selectedIds, op)} onpin={(v) => setPinned(selectedIds, v)} onclear={() => setSelection([])} onrequestdelete={() => void requestDelete(selectedIds)}
                         oncanceldelete={() => (confirmItemDelete = false)} onconfirmdelete={() => void confirmDelete()} />
  {:else if detail}
    <h2>Selected item</h2>
    <p class="hint">Select an item on the canvas or in the list to edit its position, size, text and connections. Select several to move, colour or delete them together.</p>
  {/if}
</aside>

<style>
  aside { flex: none; background: var(--surface); overflow: auto; padding: 0.75rem; display: flex; flex-direction: column; gap: 0.6rem; }
  aside:first-child { width: 16rem; border-right: 1px solid var(--divider); }
  .inspector { width: 19rem; border-left: 1px solid var(--divider); display: block; }
  main { flex: 1; min-width: 0; overflow: auto; padding: 0.75rem 1rem 1.5rem; display: flex; flex-direction: column; gap: 0.5rem; }
  h1 { font-size: 1.2rem; margin: 0; }
  h2 { margin: 0; font-size: 1rem; }
  .head { display: flex; gap: 0.75rem; align-items: center; flex-wrap: wrap; }
  .rename { display: flex; gap: 0.4rem; align-items: end; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  input { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.4rem; color: var(--fg); min-width: 0; }
  button { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.5; cursor: not-allowed; }
  button[aria-pressed='true'] { background: var(--accent-soft); border-color: var(--accent); }
  button.danger { color: #b3261e; border-color: #b3261e; }
  .boards { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.1rem; }
  .boards button { width: 100%; text-align: left; border-color: transparent; background: none; display: flex; flex-direction: column; }
  .boards button:hover { background: var(--hover); }
  .boards button.active { background: var(--accent-soft); border-color: var(--accent); }
  .bname { font-weight: 600; }
  .new { display: flex; flex-direction: column; gap: 0.5rem; }
  .muted { color: var(--muted); }
  .small { font-size: 0.75rem; }
  .pad { padding: 1rem; }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 0.6rem; border-radius: var(--radius); font-size: 0.85rem; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); margin: 0; }
  .toolbar { display: flex; flex-wrap: wrap; gap: 0.5rem 1rem; align-items: end; }
  .group { display: flex; gap: 0.25rem; flex-wrap: wrap; align-items: end; }
  label.check { flex-direction: row; align-items: center; gap: 0.3rem; color: var(--fg); align-self: center; }
  .grid-size { width: 4.5rem; }
  .zoom { min-width: 3rem; text-align: center; align-self: center; }
  .stage { flex: 1; height: 62vh; min-height: 20rem; border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); overflow: hidden; }
  .hint { color: var(--muted); font-size: 0.85rem; margin: 0; }
</style>
