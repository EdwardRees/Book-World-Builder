<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { page } from '$app/state';
  import { data } from '$lib/data';
  import { assetUrl, pickAndImport } from '$lib/assets';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import BoardCanvas from '$lib/components/BoardCanvas.svelte';
  import BoardInspector from '$lib/components/BoardInspector.svelte';
  import BoardList from '$lib/components/BoardList.svelte';
  import EntryPicker from '$lib/components/EntryPicker.svelte';
  import { createMoveQueue, debounced, fitView, itemTitle, nextFront, placeNew, viewOf, zoomAt } from '$lib/boards';
  import type { View } from '$lib/boards';
  import { sizeSentence } from '$lib/boardResize';
  import type { Box } from '$lib/boardResize';
  import type { BoardDetail, BoardItem, BoardItemInput, BoardItemUpdate, BoardSummary, EntrySummary } from '$lib/types';

  const worldId = $derived(manuscript.book?.world_id ?? null);

  let boards = $state<BoardSummary[]>([]);
  let entries = $state<EntrySummary[]>([]);
  let detail = $state<BoardDetail | null>(null);
  let selectedId = $state<string | null>(null);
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

  const board = $derived(detail?.board ?? null);
  const selected = $derived(detail?.items.find((i) => i.id === selectedId) ?? null);
  const say = (m: string) => { status = m; };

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
  const moves = createMoveQueue(async (m) => { if (boardId) await data.moveBoardItems(boardId, m); }, 400, saveFailed);
  const patches = new Map<string, BoardItemUpdate>();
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

  function patchLocal(id: string, patch: Partial<BoardItem>) {
    if (!detail) return;
    detail = { ...detail, items: detail.items.map((i) => (i.id === id ? { ...i, ...patch } : i)) };
  }

  function onmove(id: string, x: number, y: number, commit: boolean) {
    patchLocal(id, { x, y });
    moves.set(id, x, y);
    if (commit) void flushAll();
  }

  /** A resize (handle drag or Alt+arrow): applied at once, sent with the position batch after a pause. */
  function onresize(id: string, box: Box, commit: boolean, via: 'pointer' | 'key') {
    patchLocal(id, box);
    moves.set(id, box.x, box.y, box.width, box.height);
    if (commit) void flushAll();
    if (commit || via === 'key') {
      const it = detail?.items.find((i) => i.id === id);
      if (it) say(sizeSentence(itemTitle(it), box));
    }
  }

  function onupdate(patch: BoardItemUpdate) {
    if (!selected) return;
    const id = selected.id;
    const { x, y, ...rest } = patch;
    if (x !== undefined || y !== undefined) onmove(id, x ?? selected.x, y ?? selected.y, false);
    if (Object.keys(rest).length) {
      patchLocal(id, rest as Partial<BoardItem>);
      patches.set(id, { ...patches.get(id), ...rest });
      patchSaver.call();
    }
  }

  // ---- boards ----
  async function refreshBoards() {
    if (!worldId) return;
    const [b, e] = await Promise.all([data.listBoards(worldId), data.listEntries(worldId)]);
    boards = b;
    entries = e;
  }
  $effect(() => { if (worldId) void run(refreshBoards); });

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
      selectedId = null;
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
    detail = null; boardId = null; selectedId = null; confirmBoardDelete = false; loaded = false;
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
    selectedId = it.id;
    confirmItemDelete = false;
    say(`Added ${it.kind === 'entry' ? `card for ${it.entry_name}` : it.kind}.`);
    void run(refreshBoards);
    await tick();
    document.querySelector<HTMLElement>(`[data-item="${it.id}"]`)?.focus();
  }
  const addNote = () => addItem({ kind: 'note' });
  async function addEntry(id: string | null) {
    if (!id || !detail) return;
    const existing = detail.items.find((i) => i.entry_id === id);
    if (existing) { selectedId = existing.id; say(`${existing.entry_name} is already on this board and is now selected.`); return; }
    await addItem({ kind: 'entry', entry_id: id });
  }
  async function addImage() {
    if (!worldId) return;
    const a = await run(() => pickAndImport(worldId!));
    if (a) await addItem({ kind: 'image', asset_id: a.id });
  }

  function select(id: string | null) { if (id !== selectedId) { selectedId = id; confirmItemDelete = false; } }

  function front() {
    if (!detail || !selected) return;
    onupdate({ z: nextFront(detail.items) });
    say('Brought to front.');
  }

  async function requestDelete(id: string) {
    selectedId = id;
    confirmItemDelete = true;
    await tick();
    document.querySelector<HTMLElement>('.inspector .danger button')?.focus();
  }
  async function confirmDelete() {
    if (!detail || !selected) return;
    const it = selected;
    moves.forget(it.id);
    patches.delete(it.id);
    await flushAll();
    if (await run(() => data.deleteBoardItem(it.id)) === undefined && error) return;
    detail = {
      ...detail,
      items: detail.items.filter((i) => i.id !== it.id),
      links: detail.links.filter((l) => l.from_item_id !== it.id && l.to_item_id !== it.id)
    };
    selectedId = null;
    confirmItemDelete = false;
    say(`Deleted ${itemTitle(it)}.`);
    void run(refreshBoards);
    await tick();
    (document.querySelector('.viewport') as HTMLElement | null)?.focus();
  }

  async function connect(toId: string, label: string | null) {
    if (!detail || !selected) return;
    const from = selected;
    const l = await run(() => data.createBoardLink(detail!.board.id, from.id, toId, label));
    if (!l || !detail) return;
    detail = { ...detail, links: [...detail.links, l] };
    const to = detail.items.find((i) => i.id === toId);
    say(`Connected ${itemTitle(from)} to ${to ? itemTitle(to) : 'item'}.`);
    void run(refreshBoards);
  }
  async function disconnect(linkId: string) {
    if (!detail) return;
    if (await run(() => data.deleteBoardLink(linkId)) === undefined && error) return;
    detail = { ...detail, links: detail.links.filter((l) => l.id !== linkId) };
    say('Connection removed.');
    void run(refreshBoards);
  }
  async function relabel(linkId: string, label: string | null) {
    const l = await run(() => data.updateBoardLink(linkId, label));
    if (l && detail) detail = { ...detail, links: detail.links.map((x) => (x.id === linkId ? l : x)) };
  }

  // ---- view controls ----
  const zoomBy = (f: number) => { view = zoomAt(view, { width: stageW, height: stageH }, f); };
  const fit = () => { view = detail?.items.length ? fitView(detail.items, { width: stageW, height: stageH }) : { zoom: 1, cx: 0, cy: 0 }; };
</script>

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
      {#if mode === 'canvas'}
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
        <BoardCanvas items={detail.items} links={detail.links} selectedId={selectedId} {imageUrls} bind:view {lockImages}
                     onselect={select} {onmove} {onresize} ondelete={(id) => void requestDelete(id)} />
      {:else}
        <BoardList items={detail.items} links={detail.links} {selectedId} onselect={select} ondisconnect={(id) => void disconnect(id)} />
      {/if}
    </div>
    <p class="hint">Drag to move items and to pan; drag a handle on the selected item to resize it (Shift keeps proportions). Keyboard: Tab moves between items, arrow keys move the selected item, Alt plus arrow keys resize it (Shift for larger steps), Delete removes it. The list view and the panel on the right do everything without dragging.</p>
  {/if}
</main>

<aside class="inspector" aria-label="Selected item">
  {#if detail && selected}
    {#key selected.id}
      <BoardInspector item={selected} items={detail.items} links={detail.links} confirmDelete={confirmItemDelete}
                      {lockImages} onlockimages={(v) => (lockImages = v)} {onupdate} onfront={front} onconnect={(to, l) => void connect(to, l)} ondisconnect={(id) => void disconnect(id)}
                      onlabel={(id, l) => void relabel(id, l)} onrequestdelete={() => (confirmItemDelete = true)}
                      oncanceldelete={() => (confirmItemDelete = false)} onconfirmdelete={() => void confirmDelete()} />
    {/key}
  {:else if detail}
    <h2>Selected item</h2>
    <p class="hint">Select an item on the canvas or in the list to edit its position, size, text and connections.</p>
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
  .zoom { min-width: 3rem; text-align: center; align-self: center; }
  .stage { flex: 1; height: 62vh; min-height: 20rem; border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); overflow: hidden; }
  .hint { color: var(--muted); font-size: 0.85rem; margin: 0; }
</style>
