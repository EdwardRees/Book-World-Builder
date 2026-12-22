<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import { page } from '$app/state';
  import { data } from '$lib/data';
  import { assetUrl, pickAndImport } from '$lib/assets';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import EntryPicker from '$lib/components/EntryPicker.svelte';
  import MapCanvas from '$lib/components/MapCanvas.svelte';
  import {
    COLOR_NAMES, PATH_KINDS, PATH_STYLE, PIN_ICONS, aspectOf, centerOn, defaultPath, defaultRegion, descendantIds,
    initialView, insertPointAfter, mapForEntry, mapTree, movePoint, panBy, parseCoord, removePoint, safeColor, setPoint,
    viewCenter, zoomAt, polygonCentroid, pathMidpoint
  } from '$lib/maps';
  import type { ItemKind, Tool, View } from '$lib/maps';
  import type {
    EntrySummary, MapDetail, MapPath, MapPin, MapPoint, MapRegion, MapSummary, PathKind, PinIcon
  } from '$lib/types';

  const worldId = $derived(manuscript.book?.world_id ?? null);

  let maps = $state<MapSummary[]>([]);
  let entries = $state<EntrySummary[]>([]);
  let detail = $state<MapDetail | null>(null);
  let image = $state<{ url: string | null; alt: string; aspect: number }>({ url: null, alt: '', aspect: aspectOf(null, null) });
  let selected = $state<{ kind: ItemKind; id: string } | null>(null);
  let tool = $state<Tool>('select');
  let draft = $state<MapPoint[]>([]);
  let view = $state<View>(initialView(aspectOf(null, null)));
  let mode = $state<'map' | 'list'>('map');
  let error = $state<string | null>(null);
  let status = $state('');
  let loading = $state(false);

  let creating = $state(false);
  let newName = $state('');
  let newImage = $state<{ id: string; name: string } | null>(null);
  let confirmMapDelete = $state(false);
  let confirmItem = $state<{ kind: ItemKind; id: string } | null>(null);
  let busy = $state(false);

  const places = $derived(entries.filter((e) => e.type === 'place'));
  const entryName = (id: string | null) => entries.find((e) => e.id === id)?.name ?? null;
  const tree = $derived(mapTree(maps));
  const mapId = $derived(detail?.map.id ?? null);
  const aspect = $derived(image.aspect);
  const parentChoices = $derived(detail ? maps.filter((m) => !descendantIds(maps, detail!.map.id).has(m.id)) : []);
  const breadcrumb = $derived.by(() => {
    const out: MapSummary[] = [];
    let cur = maps.find((m) => m.id === mapId) ?? null;
    const seen = new Set<string>();
    while (cur && !seen.has(cur.id)) {
      seen.add(cur.id);
      out.unshift(cur);
      cur = maps.find((m) => m.id === cur!.parent_map_id) ?? null;
    }
    return out;
  });

  const selPin = $derived(selected?.kind === 'pin' ? detail?.pins.find((p) => p.id === selected!.id) ?? null : null);
  const selRegion = $derived(selected?.kind === 'region' ? detail?.regions.find((p) => p.id === selected!.id) ?? null : null);
  const selPath = $derived(selected?.kind === 'path' ? detail?.paths.find((p) => p.id === selected!.id) ?? null : null);
  const selEntryId = $derived(selPin?.entry_id ?? selRegion?.entry_id ?? selPath?.entry_id ?? null);
  const drillMap = $derived(mapForEntry(maps, selEntryId, mapId));

  // ---- helpers ----
  const say = (msg: string) => { status = msg; };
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
  const focusId = async (id: string) => { await tick(); (document.getElementById(id) as HTMLElement | null)?.focus(); };

  async function refreshMaps() {
    const w = worldId;
    if (!w) return;
    const [m, e] = await Promise.all([data.listMaps(w), data.listEntries(w)]);
    if (worldId !== w) return;
    maps = m;
    entries = e;
  }

  // Another world: the open map belongs to the old one, so it closes (its pending moves still go out).
  let mapsWorld: string | null = null;
  $effect(() => {
    const w = worldId;
    if (!w) return;
    untrack(() => {
      if (mapsWorld && mapsWorld !== w) {
        void flushMoves();
        loadToken++;
        detail = null; selected = null; confirmMapDelete = false; loading = false;
      }
      mapsWorld = w;
      void run(refreshMaps);
    });
  });

  // ---- opening a map ----
  let loadToken = 0;
  async function openMap(id: string, itemId: string | null = null) {
    await flushMoves();
    const token = ++loadToken;
    loading = true;
    try {
      const d = await data.getMap(id);
      let next = { url: null as string | null, alt: '', aspect: aspectOf(null, null) };
      if (d.map.image_asset_id) {
        try {
          const [asset, url] = await Promise.all([data.getAsset(d.map.image_asset_id), assetUrl(d.map.image_asset_id)]);
          next = { url, alt: asset.alt_text || `Map image for ${d.map.name}`, aspect: aspectOf(asset.width, asset.height) };
        } catch (e) {
          error = `The map image could not be loaded: ${e}`;
        }
      }
      if (token !== loadToken) return;
      detail = d;
      image = next;
      view = initialView(next.aspect);
      tool = 'select';
      draft = [];
      confirmMapDelete = false;
      confirmItem = null;
      selected = null;
      if (itemId) {
        const kind: ItemKind | null = d.pins.some((p) => p.id === itemId) ? 'pin'
          : d.regions.some((p) => p.id === itemId) ? 'region' : d.paths.some((p) => p.id === itemId) ? 'path' : null;
        if (kind) {
          selected = { kind, id: itemId };
          const pts = kind === 'pin' ? d.pins.filter((p) => p.id === itemId).map((p) => [p.x, p.y] as MapPoint)
            : kind === 'region' ? d.regions.find((p) => p.id === itemId)!.points : d.paths.find((p) => p.id === itemId)!.points;
          const c = kind === 'region' ? polygonCentroid(pts) : kind === 'path' ? pathMidpoint(pts) : pts[0];
          view = centerOn(zoomAt(view, next.aspect, 3), next.aspect, c);
        }
      }
      error = null;
      say(`Opened map ${d.map.name}.`);
    } catch (e) {
      if (token === loadToken) error = String(e);
    } finally {
      if (token === loadToken) loading = false;
    }
  }

  // Deep links: /atlas?map=ID&item=ID
  let appliedLink = '';
  $effect(() => {
    const m = page.url.searchParams.get('map');
    const it = page.url.searchParams.get('item');
    const key = `${m}|${it}`;
    if (!m || key === appliedLink) return;
    appliedLink = key;
    untrack(() => void openMap(m, it));
  });

  async function reloadDetail() {
    if (detail) await openMapKeepingView(detail.map.id);
  }
  async function openMapKeepingView(id: string) {
    const d = await data.getMap(id);
    detail = d;
    if (selected && ![...d.pins, ...d.regions, ...d.paths].some((x) => x.id === selected!.id)) selected = null;
  }

  // ---- map list and settings ----
  async function createMap(ev: SubmitEvent) {
    ev.preventDefault();
    if (!worldId || !newName.trim() || busy) return;
    busy = true;
    const m = await run(() => data.createMap(worldId!, { name: newName, image_asset_id: newImage?.id ?? null }));
    busy = false;
    if (!m) return;
    newName = ''; newImage = null; creating = false;
    await run(refreshMaps);
    await openMap(m.id);
    say(`Created map ${m.name}.`);
  }

  async function chooseNewImage() {
    if (!worldId) return;
    const a = await run(() => pickAndImport(worldId!));
    if (a) newImage = { id: a.id, name: a.file_name };
  }

  async function updateMap(update: Parameters<typeof data.updateMap>[1]) {
    if (!detail) return;
    const r = await run(() => data.updateMap(detail!.map.id, update));
    if (!r) { await tick(); return; }
    detail = { ...detail, map: r };
    await run(refreshMaps);
  }

  async function changeImage(pick: boolean) {
    if (!detail || !worldId || busy) return;
    busy = true;
    const old = detail.map.image_asset_id;
    try {
      let next: string | null = null;
      if (pick) {
        const a = await run(() => pickAndImport(worldId!));
        if (!a) return;
        next = a.id;
      }
      if (next === old) return;
      await updateMap({ image_asset_id: next });
      if (old) await data.deleteAsset(old, false).catch(() => undefined); // only removed when nothing else uses it
      await openMap(detail.map.id);
    } finally {
      busy = false;
    }
  }

  async function deleteMap() {
    if (!detail) return;
    const name = detail.map.name;
    const id = detail.map.id;
    const ok = await run(async () => { await data.deleteMap(id); return true; });
    if (!ok) return;
    detail = null; selected = null; confirmMapDelete = false;
    await run(refreshMaps);
    say(`Deleted map ${name}.`);
  }

  // ---- items ----
  const nextLabel = (base: string, count: number) => `${base} ${count + 1}`;

  async function addPin(p: MapPoint) {
    if (!detail) return;
    const created = await run(() => data.createMapPin(detail!.map.id, { label: nextLabel('Pin', detail!.pins.length), x: p[0], y: p[1] }));
    if (!created) return;
    detail = { ...detail, pins: [...detail.pins, created] };
    selected = { kind: 'pin', id: created.id };
    say('Pin added. Name it in the inspector.');
    void run(refreshMaps);
    void focusId('insp-label');
  }

  async function addRegion(points: MapPoint[]) {
    if (!detail) return;
    const created = await run(() => data.createMapRegion(detail!.map.id, { label: nextLabel('Region', detail!.regions.length), points }));
    if (!created) return;
    detail = { ...detail, regions: [...detail.regions, created] };
    selected = { kind: 'region', id: created.id };
    say('Region added. Name it and adjust its points in the inspector.');
    void run(refreshMaps);
    void focusId('insp-label');
  }

  async function addPath(points: MapPoint[]) {
    if (!detail) return;
    const created = await run(() => data.createMapPath(detail!.map.id, { kind: 'road', label: nextLabel('Path', detail!.paths.length), points }));
    if (!created) return;
    detail = { ...detail, paths: [...detail.paths, created] };
    selected = { kind: 'path', id: created.id };
    say('Path added. Name it and adjust its points in the inspector.');
    void run(refreshMaps);
    void focusId('insp-label');
  }

  const centre = () => viewCenter(view, aspect);

  function setTool(t: Tool) {
    tool = tool === t ? 'select' : t;
    draft = [];
    if (tool === 'select') say('Selection mode.');
    else if (tool === 'pin') say('Click the map to place a pin, or use Add pin at centre.');
    else say(`Click the map to add points to the ${tool}, then choose Finish. Or use Add point at centre.`);
  }

  const minPoints = $derived(tool === 'region' ? 3 : 2);
  async function finishDraft() {
    if (draft.length < minPoints) { error = `A ${tool} needs at least ${minPoints} points.`; return; }
    const pts = draft;
    const t = tool;
    draft = []; tool = 'select';
    if (t === 'region') await addRegion(pts); else await addPath(pts);
  }
  function cancelDraft() { draft = []; tool = 'select'; say('Drawing cancelled.'); }

  function onClickMap(p: MapPoint) {
    if (tool === 'pin') { tool = 'select'; void addPin(p); }
    else if (tool === 'region' || tool === 'path') { draft = [...draft, p]; say(`${draft.length} ${draft.length === 1 ? 'point' : 'points'} placed.`); }
  }
  function onToolKey(key: 'Enter' | 'Escape') {
    if (key === 'Escape') cancelDraft();
    else if (tool === 'pin') void addPin(centre());
    else if (draft.length >= minPoints) void finishDraft();
    else { draft = [...draft, centre()]; say(`${draft.length} points placed.`); }
  }

  // Moves are applied at once and saved shortly after (arrow keys fire repeatedly); a drag saves on release.
  const pendingMoves = new Map<string, { kind: ItemKind; id: string; points: MapPoint[] }>();
  let moveTimer: ReturnType<typeof setTimeout> | null = null;

  function setLocalPoints(kind: ItemKind, id: string, points: MapPoint[]) {
    if (!detail) return;
    if (kind === 'pin') detail = { ...detail, pins: detail.pins.map((p) => (p.id === id ? { ...p, x: points[0][0], y: points[0][1] } : p)) };
    else if (kind === 'region') detail = { ...detail, regions: detail.regions.map((p) => (p.id === id ? { ...p, points } : p)) };
    else detail = { ...detail, paths: detail.paths.map((p) => (p.id === id ? { ...p, points } : p)) };
  }

  async function flushMoves() {
    if (moveTimer) { clearTimeout(moveTimer); moveTimer = null; }
    const moves = [...pendingMoves.values()];
    pendingMoves.clear();
    for (const m of moves) {
      const ok = await run(async () => {
        if (m.kind === 'pin') await data.updateMapPin(m.id, { x: m.points[0][0], y: m.points[0][1] });
        else if (m.kind === 'region') await data.updateMapRegion(m.id, { points: m.points });
        else await data.updateMapPath(m.id, { points: m.points });
        return true;
      });
      if (!ok) await reloadDetail().catch(() => undefined);
    }
  }

  function onPoints(kind: ItemKind, id: string, points: MapPoint[], commit: boolean) {
    setLocalPoints(kind, id, points);
    pendingMoves.set(`${kind}:${id}`, { kind, id, points });
    if (moveTimer) clearTimeout(moveTimer);
    if (commit) void flushMoves();
    else moveTimer = setTimeout(() => void flushMoves(), 500);
  }
  onDestroy(() => void flushMoves());

  // Edits from the inspector or the list (saved immediately).
  async function savePin(id: string, update: Parameters<typeof data.updateMapPin>[1]) {
    if (!detail) return;
    const r = await run(() => data.updateMapPin(id, update));
    if (r) detail = { ...detail, pins: detail.pins.map((p) => (p.id === id ? r : p)) };
    else await reloadDetail().catch(() => undefined);
  }
  async function saveRegion(id: string, update: Parameters<typeof data.updateMapRegion>[1]) {
    if (!detail) return;
    const r = await run(() => data.updateMapRegion(id, update));
    if (r) detail = { ...detail, regions: detail.regions.map((p) => (p.id === id ? r : p)) };
    else await reloadDetail().catch(() => undefined);
  }
  async function savePath(id: string, update: Parameters<typeof data.updateMapPath>[1]) {
    if (!detail) return;
    const r = await run(() => data.updateMapPath(id, update));
    if (r) detail = { ...detail, paths: detail.paths.map((p) => (p.id === id ? r : p)) };
    else await reloadDetail().catch(() => undefined);
  }

  async function deleteItem(kind: ItemKind, id: string) {
    if (!detail) return;
    const ok = await run(async () => {
      if (kind === 'pin') await data.deleteMapPin(id);
      else if (kind === 'region') await data.deleteMapRegion(id);
      else await data.deleteMapPath(id);
      return true;
    });
    confirmItem = null;
    if (!ok) return;
    pendingMoves.delete(`${kind}:${id}`);
    detail = {
      ...detail,
      pins: kind === 'pin' ? detail.pins.filter((p) => p.id !== id) : detail.pins,
      regions: kind === 'region' ? detail.regions.filter((p) => p.id !== id) : detail.regions,
      paths: kind === 'path' ? detail.paths.filter((p) => p.id !== id) : detail.paths
    };
    if (selected?.id === id) selected = null;
    say(`Deleted ${kind}.`);
    void run(refreshMaps);
  }

  function coordInput(ev: Event, current: number, apply: (n: number) => void) {
    const el = ev.currentTarget as HTMLInputElement;
    const n = parseCoord(el.value);
    if (n === null) {
      error = 'Coordinates must be numbers between 0 and 1.';
      el.value = String(current);
      return;
    }
    apply(n);
  }

  function showOnMap(kind: ItemKind, id: string) {
    selected = { kind, id };
    mode = 'map';
    const d = detail;
    if (!d) return;
    const pts = kind === 'pin' ? d.pins.filter((p) => p.id === id).map((p) => [p.x, p.y] as MapPoint)
      : kind === 'region' ? d.regions.find((p) => p.id === id)?.points : d.paths.find((p) => p.id === id)?.points;
    if (pts?.length) {
      const c = kind === 'region' ? polygonCentroid(pts) : kind === 'path' ? pathMidpoint(pts) : pts[0];
      view = centerOn(view, aspect, c);
    }
  }
  function centerSelection() {
    if (selected) showOnMap(selected.kind, selected.id);
  }

  const colorOptions = (cur: string | null) => {
    const opts: string[] = [...COLOR_NAMES];
    if (cur && !opts.includes(cur)) opts.push(cur);
    return opts;
  };
  const kindLabel = (k: PathKind) => PATH_KINDS.find((x) => x.kind === k)?.label ?? k;
  const fmt = (n: number) => String(Math.round(n * 10000) / 10000);
</script>

<aside aria-label="Maps">
  <div class="head">
    <h2>Atlas</h2>
    <button type="button" onclick={() => (creating = !creating)} aria-expanded={creating}>New map</button>
  </div>

  {#if creating}
    <form class="new" onsubmit={createMap}>
      <label>Name <input bind:value={newName} required maxlength="200" /></label>
      <div class="imgrow">
        <button type="button" onclick={chooseNewImage}>{newImage ? 'Change image…' : 'Choose image…'}</button>
        <span class="muted">{newImage ? newImage.name : 'No image (optional)'}</span>
      </div>
      <button type="submit" disabled={busy}>Create map</button>
    </form>
  {/if}

  {#if tree.length}
    <ul class="tree" aria-label="Maps">
      {#each tree as row (row.map.id)}
        <li style="padding-left: {row.depth * 0.9}rem">
          <button type="button" class:active={row.map.id === mapId} aria-current={row.map.id === mapId ? 'true' : undefined}
                  onclick={() => openMap(row.map.id)}>
            <span class="mname">{row.map.name}</span>
            <span class="muted small">
              {row.map.entry_name ? `${row.map.entry_name} · ` : ''}{row.map.pin_count} pins, {row.map.region_count} regions, {row.map.path_count} paths
            </span>
          </button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="muted">No maps yet. Create one with “New map”.</p>
  {/if}
</aside>

<main>
  {#if error}<div class="err" role="alert">{error}</div>{/if}
  <p class="sr" role="status" aria-live="polite">{status}</p>

  {#if !detail}
    <p class="muted pad">{loading ? 'Loading…' : 'Select a map, or create a new one.'}</p>
  {:else}
    {#key detail.map.id}
      <div class="top">
        <nav aria-label="Map hierarchy" class="crumbs">
          {#each breadcrumb as b, i (b.id)}
            {#if i > 0}<span aria-hidden="true">›</span>{/if}
            {#if b.id === mapId}<strong aria-current="page">{b.name}</strong>
            {:else}<a href="/atlas?map={b.id}" onclick={(e) => { e.preventDefault(); void openMap(b.id); }}>{b.name}</a>{/if}
          {/each}
        </nav>
        <details class="settings">
          <summary>Map settings</summary>
          <div class="grid">
            <label>Name
              <input value={detail.map.name} maxlength="200" onchange={(e) => { const v = e.currentTarget.value; if (!v.trim()) { e.currentTarget.value = detail!.map.name; error = 'Map name can’t be empty.'; } else void updateMap({ name: v }); }} />
            </label>
            <label>Scale note
              <input value={detail.map.scale_note ?? ''} maxlength="1000" placeholder="e.g. 1 cm = 10 km" onchange={(e) => updateMap({ scale_note: e.currentTarget.value || null })} />
            </label>
            <label>Inside map
              <select value={detail.map.parent_map_id ?? ''} onchange={(e) => updateMap({ parent_map_id: e.currentTarget.value || null })}>
                <option value="">None (top level)</option>
                {#each parentChoices as m (m.id)}<option value={m.id}>{m.name}</option>{/each}
              </select>
            </label>
            <EntryPicker label="Attached place" entries={places} value={detail.map.entry_id} placeholder="No place"
                         onchange={(id) => updateMap({ entry_id: id })} />
          </div>
          <div class="row">
            <button type="button" disabled={busy} onclick={() => changeImage(true)}>{detail.map.image_asset_id ? 'Replace image…' : 'Choose image…'}</button>
            {#if detail.map.image_asset_id}<button type="button" disabled={busy} onclick={() => changeImage(false)}>Remove image</button>{/if}
            <span class="grow"></span>
            {#if confirmMapDelete}
              <span>Delete “{detail.map.name}” with its {detail.pins.length + detail.regions.length + detail.paths.length} items? Sub-maps are kept.</span>
              <button type="button" class="danger" onclick={deleteMap}>Delete map</button>
              <button type="button" onclick={() => (confirmMapDelete = false)}>Cancel</button>
            {:else}
              <button type="button" class="danger" onclick={() => (confirmMapDelete = true)}>Delete map…</button>
            {/if}
          </div>
        </details>
      </div>

      <div class="toolbar" role="toolbar" aria-label="Map tools">
        <div class="group" role="group" aria-label="View">
          <button type="button" aria-pressed={mode === 'map'} onclick={() => (mode = 'map')}>Map</button>
          <button type="button" aria-pressed={mode === 'list'} onclick={() => (mode = 'list')}>List</button>
        </div>
        <div class="group" role="group" aria-label="Add">
          <button type="button" aria-pressed={tool === 'pin'} onclick={() => setTool('pin')}>Add pin (click map)</button>
          <button type="button" onclick={() => addPin(centre())}>Add pin at centre</button>
          <button type="button" aria-pressed={tool === 'region'} onclick={() => setTool('region')}>Draw region</button>
          <button type="button" aria-pressed={tool === 'path'} onclick={() => setTool('path')}>Draw path</button>
          <button type="button" onclick={() => addRegion(defaultRegion(centre()))}>Add region at centre</button>
          <button type="button" onclick={() => addPath(defaultPath(centre()))}>Add path at centre</button>
        </div>
        {#if mode === 'map'}
          <div class="group" role="group" aria-label="Zoom and pan">
            <button type="button" aria-label="Zoom in" onclick={() => (view = zoomAt(view, aspect, 1.25))}>+</button>
            <button type="button" aria-label="Zoom out" onclick={() => (view = zoomAt(view, aspect, 1 / 1.25))}>−</button>
            <button type="button" onclick={() => (view = initialView(aspect))}>Reset view</button>
            <button type="button" disabled={!selected} onclick={centerSelection}>Centre on selection</button>
            <button type="button" aria-label="Pan left" onclick={() => (view = panBy(view, aspect, -0.25, 0))}>←</button>
            <button type="button" aria-label="Pan up" onclick={() => (view = panBy(view, aspect, 0, -0.25))}>↑</button>
            <button type="button" aria-label="Pan down" onclick={() => (view = panBy(view, aspect, 0, 0.25))}>↓</button>
            <button type="button" aria-label="Pan right" onclick={() => (view = panBy(view, aspect, 0.25, 0))}>→</button>
          </div>
        {/if}
      </div>

      {#if tool === 'region' || tool === 'path'}
        <div class="drawbar" role="group" aria-label="Drawing a {tool}">
          <span aria-live="polite">Drawing a {tool}: {draft.length} {draft.length === 1 ? 'point' : 'points'} (need {minPoints}+).</span>
          <button type="button" onclick={() => { draft = [...draft, centre()]; }}>Add point at centre</button>
          <button type="button" disabled={!draft.length} onclick={() => (draft = draft.slice(0, -1))}>Undo last point</button>
          <button type="button" disabled={draft.length < minPoints} onclick={finishDraft}>Finish</button>
          <button type="button" onclick={cancelDraft}>Cancel</button>
        </div>
      {:else if tool === 'pin'}
        <div class="drawbar" role="group" aria-label="Placing a pin">
          <span>Click the map to place the pin.</span>
          <button type="button" onclick={() => { tool = 'select'; void addPin(centre()); }}>Place at centre</button>
          <button type="button" onclick={cancelDraft}>Cancel</button>
        </div>
      {/if}

      {#if mode === 'map'}
        <div class="stage">
          <MapCanvas {aspect} imageUrl={image.url} imageAlt={image.alt} pins={detail.pins} regions={detail.regions} paths={detail.paths}
                     {selected} {tool} {draft} bind:view onselect={(s) => { selected = s; confirmItem = null; }}
                     onclickmap={onClickMap} onpoints={onPoints} ontoolkey={onToolKey} />
        </div>
        <p class="hint">
          Wheel or +/− to zoom, drag or arrow keys to pan. Press Enter on a pin, region or path to select it, then use the arrow keys
          (Shift for bigger steps) to move it. Everything can also be edited in the inspector or the List view.
        </p>
        <ul class="legend" aria-label="Path styles">
          {#each PATH_KINDS as k (k.kind)}
            <li>
              <svg width="38" height="10" aria-hidden="true">
                <line x1="2" y1="5" x2="36" y2="5" stroke="currentColor" stroke-width={PATH_STYLE[k.kind].width}
                      stroke-dasharray={PATH_STYLE[k.kind].dash || undefined} stroke-linecap={PATH_STYLE[k.kind].cap} />
              </svg>
              {k.label}
            </li>
          {/each}
        </ul>
        {#if !detail.map.image_asset_id}<p class="hint">This map has no image yet. Choose one in Map settings.</p>{/if}
      {:else}
        <div class="lists">
          {#snippet actions(kind: ItemKind, id: string, label: string)}
            <td class="acts">
              <button type="button" onclick={() => { selected = { kind, id }; void focusId('insp-label'); }} aria-label="Edit {label}">Edit</button>
              <button type="button" onclick={() => showOnMap(kind, id)} aria-label="Show {label} on the map">Show on map</button>
              {#if confirmItem?.id === id}
                <button type="button" class="danger" onclick={() => deleteItem(kind, id)}>Confirm delete</button>
                <button type="button" onclick={() => (confirmItem = null)}>Cancel</button>
              {:else}
                <button type="button" class="danger" aria-label="Delete {label}" onclick={() => (confirmItem = { kind, id })}>Delete</button>
              {/if}
            </td>
          {/snippet}
          {#snippet linked(id: string | null)}
            <td>{#if id}<a href="/world?entry={id}">{entryName(id) ?? 'Entry'}</a>{:else}<span class="muted">None</span>{/if}</td>
          {/snippet}

          <h3>Pins ({detail.pins.length})</h3>
          {#if detail.pins.length}
            <table>
              <caption class="sr">Pins on this map</caption>
              <thead><tr><th scope="col">Label</th><th scope="col">Position</th><th scope="col">Linked entry</th><th scope="col">Actions</th></tr></thead>
              <tbody>
                {#each detail.pins as p (p.id)}
                  <tr class:sel={selected?.id === p.id}>
                    <th scope="row">{p.label}</th><td>{fmt(p.x)}, {fmt(p.y)}</td>{@render linked(p.entry_id)}{@render actions('pin', p.id, p.label)}
                  </tr>
                {/each}
              </tbody>
            </table>
          {:else}<p class="muted">No pins.</p>{/if}

          <h3>Regions ({detail.regions.length})</h3>
          {#if detail.regions.length}
            <table>
              <caption class="sr">Regions on this map</caption>
              <thead><tr><th scope="col">Label</th><th scope="col">Points</th><th scope="col">Linked entry</th><th scope="col">Actions</th></tr></thead>
              <tbody>
                {#each detail.regions as r (r.id)}
                  <tr class:sel={selected?.id === r.id}>
                    <th scope="row">{r.label}</th><td>{r.points.length}</td>{@render linked(r.entry_id)}{@render actions('region', r.id, r.label)}
                  </tr>
                {/each}
              </tbody>
            </table>
          {:else}<p class="muted">No regions.</p>{/if}

          <h3>Paths ({detail.paths.length})</h3>
          {#if detail.paths.length}
            <table>
              <caption class="sr">Paths on this map</caption>
              <thead><tr><th scope="col">Label</th><th scope="col">Kind</th><th scope="col">Points</th><th scope="col">Linked entry</th><th scope="col">Actions</th></tr></thead>
              <tbody>
                {#each detail.paths as p (p.id)}
                  <tr class:sel={selected?.id === p.id}>
                    <th scope="row">{p.label || 'Unnamed path'}</th><td>{kindLabel(p.kind)}</td><td>{p.points.length}</td>{@render linked(p.entry_id)}{@render actions('path', p.id, p.label || 'unnamed path')}
                  </tr>
                {/each}
              </tbody>
            </table>
          {:else}<p class="muted">No paths.</p>{/if}
        </div>
      {/if}
    {/key}
  {/if}
</main>

{#snippet pointsEditor(points: MapPoint[], min: number, save: (p: MapPoint[]) => void)}
  <table class="pts">
    <caption>Points (x, y between 0 and 1)</caption>
    <thead><tr><th scope="col">#</th><th scope="col">x</th><th scope="col">y</th><th scope="col">Actions</th></tr></thead>
    <tbody>
      {#each points as p, i (i)}
        <tr>
          <th scope="row">{i + 1}</th>
          <td><input type="number" min="0" max="1" step="0.01" aria-label="Point {i + 1} x" value={p[0]}
                     onchange={(e) => coordInput(e, p[0], (n) => save(setPoint(points, i, [n, p[1]])))} /></td>
          <td><input type="number" min="0" max="1" step="0.01" aria-label="Point {i + 1} y" value={p[1]}
                     onchange={(e) => coordInput(e, p[1], (n) => save(setPoint(points, i, [p[0], n])))} /></td>
          <td class="acts">
            <button type="button" aria-label="Move point {i + 1} up" disabled={i === 0} onclick={() => save(movePoint(points, i, -1))}>↑</button>
            <button type="button" aria-label="Move point {i + 1} down" disabled={i === points.length - 1} onclick={() => save(movePoint(points, i, 1))}>↓</button>
            <button type="button" aria-label="Insert a point after point {i + 1}" onclick={() => save(insertPointAfter(points, i))}>+</button>
            <button type="button" aria-label="Remove point {i + 1}" disabled={points.length <= min} onclick={() => save(removePoint(points, i, min))}>×</button>
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
{/snippet}

<aside class="inspector" aria-label="Inspector">
  <h2>Inspector</h2>
  {#if !detail}
    <p class="muted">Open a map to edit it.</p>
  {:else if !selected || !(selPin || selRegion || selPath)}
    <p class="muted">Nothing selected. Select a pin, region or path on the map (Enter on a focused item) or choose Edit in the List view.</p>
  {:else}
    {#key selected.id}
      {#if selPin}
        {@const p = selPin}
        <h3>Pin</h3>
        <label>Label <input id="insp-label" value={p.label} maxlength="200" onchange={(e) => { const v = e.currentTarget.value; if (!v.trim()) { e.currentTarget.value = p.label; error = 'Label can’t be empty.'; } else void savePin(p.id, { label: v }); }} /></label>
        <div class="two">
          <label>x <input type="number" min="0" max="1" step="0.01" value={p.x} onchange={(e) => coordInput(e, p.x, (n) => void savePin(p.id, { x: n }))} /></label>
          <label>y <input type="number" min="0" max="1" step="0.01" value={p.y} onchange={(e) => coordInput(e, p.y, (n) => void savePin(p.id, { y: n }))} /></label>
        </div>
        <label>Icon
          <select value={p.icon ?? 'pin'} onchange={(e) => savePin(p.id, { icon: e.currentTarget.value as PinIcon })}>
            {#each PIN_ICONS as i (i)}<option value={i}>{i}</option>{/each}
          </select>
        </label>
      {:else if selRegion}
        {@const r = selRegion}
        <h3>Region</h3>
        <label>Label <input id="insp-label" value={r.label} maxlength="200" onchange={(e) => { const v = e.currentTarget.value; if (!v.trim()) { e.currentTarget.value = r.label; error = 'Label can’t be empty.'; } else void saveRegion(r.id, { label: v }); }} /></label>
        <label>Colour
          <select value={r.fill ?? ''} onchange={(e) => saveRegion(r.id, { fill: e.currentTarget.value || null })}>
            <option value="">Default</option>
            {#each colorOptions(r.fill) as c (c)}<option value={c}>{c}</option>{/each}
          </select>
        </label>
        {@render pointsEditor(r.points, 3, (pts) => saveRegion(r.id, { points: pts }))}
      {:else if selPath}
        {@const p = selPath}
        <h3>Path</h3>
        <label>Label <input id="insp-label" value={p.label ?? ''} maxlength="200" onchange={(e) => savePath(p.id, { label: e.currentTarget.value || null })} /></label>
        <label>Kind
          <select value={p.kind} onchange={(e) => savePath(p.id, { kind: e.currentTarget.value as PathKind })}>
            {#each PATH_KINDS as k (k.kind)}<option value={k.kind}>{k.label}</option>{/each}
          </select>
        </label>
        <label>Colour
          <select value={p.style ?? ''} onchange={(e) => savePath(p.id, { style: e.currentTarget.value || null })}>
            <option value="">Default</option>
            {#each colorOptions(p.style) as c (c)}<option value={c}>{c}</option>{/each}
          </select>
        </label>
        {@render pointsEditor(p.points, 2, (pts) => savePath(p.id, { points: pts }))}
      {/if}

      <EntryPicker label="Linked entry" entries={entries} value={selEntryId} placeholder="No entry"
                   onchange={(id) => {
                     if (selPin) void savePin(selPin.id, { entry_id: id });
                     else if (selRegion) void saveRegion(selRegion.id, { entry_id: id });
                     else if (selPath) void savePath(selPath.id, { entry_id: id });
                   }} />
      <div class="links">
        {#if selEntryId}<a href="/world?entry={selEntryId}">Open entry</a>{/if}
        {#if drillMap}
          <a href="/atlas?map={drillMap.id}" onclick={(e) => { e.preventDefault(); void openMap(drillMap!.id); }}>Open map “{drillMap.name}”</a>
        {/if}
      </div>
      <div class="row">
        {#if confirmItem?.id === selected.id}
          <button type="button" class="danger" onclick={() => deleteItem(selected!.kind, selected!.id)}>Confirm delete</button>
          <button type="button" onclick={() => (confirmItem = null)}>Cancel</button>
        {:else}
          <button type="button" class="danger" onclick={() => (confirmItem = { kind: selected!.kind, id: selected!.id })}>Delete {selected.kind}…</button>
        {/if}
        <button type="button" onclick={() => (selected = null)}>Deselect</button>
      </div>
    {/key}
  {/if}
</aside>

<style>
  aside { flex: none; background: var(--surface); overflow: auto; padding: 0.75rem; display: flex; flex-direction: column; gap: 0.6rem; }
  aside:first-child { width: 17rem; border-right: 1px solid var(--divider); }
  .inspector { width: 19rem; border-left: 1px solid var(--divider); }
  main { flex: 1; min-width: 0; overflow: auto; padding: 0.75rem 1rem 1.5rem; display: flex; flex-direction: column; gap: 0.5rem; }
  .head { display: flex; justify-content: space-between; align-items: center; }
  h2 { margin: 0; font-size: 1rem; }
  h3 { margin: 0.5rem 0 0.2rem; font-size: 0.85rem; text-transform: uppercase; letter-spacing: 0.05em; color: var(--muted); }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  input, select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.4rem; color: var(--fg); min-width: 0; }
  button { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.5; cursor: not-allowed; }
  button[aria-pressed='true'] { background: var(--accent-soft); border-color: var(--accent); }
  button.danger { color: #b3261e; border-color: #b3261e; }
  .new { display: flex; flex-direction: column; gap: 0.5rem; }
  .imgrow { display: flex; gap: 0.5rem; align-items: center; flex-wrap: wrap; }
  .tree { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.1rem; }
  .tree button { width: 100%; text-align: left; border-color: transparent; background: none; display: flex; flex-direction: column; }
  .tree button:hover { background: var(--hover); }
  .tree button.active { background: var(--accent-soft); border-color: var(--accent); }
  .mname { font-weight: 600; }
  .muted { color: var(--muted); font-size: 0.85rem; }
  .small { font-size: 0.75rem; }
  .pad { padding: 1rem; }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 0.6rem; border-radius: var(--radius); font-size: 0.85rem; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .top { display: flex; flex-direction: column; gap: 0.4rem; }
  .crumbs { display: flex; flex-wrap: wrap; gap: 0.4rem; align-items: center; font-size: 1rem; }
  .crumbs a { color: var(--accent); }
  .settings { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); padding: calc(0.4rem * var(--density)) calc(0.7rem * var(--density)); background: var(--surface); }
  .settings summary { cursor: pointer; font-size: 0.85rem; }
  .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(12rem, 1fr)); gap: 0.6rem; margin: 0.6rem 0; }
  .row { display: flex; gap: 0.5rem; align-items: center; flex-wrap: wrap; margin-top: 0.4rem; }
  .grow { flex: 1; }
  .toolbar { display: flex; flex-wrap: wrap; gap: 0.5rem 1rem; align-items: center; }
  .group { display: flex; gap: 0.25rem; flex-wrap: wrap; }
  .drawbar { display: flex; gap: 0.5rem; align-items: center; flex-wrap: wrap; background: var(--accent-soft); border: 1px solid var(--accent); border-radius: calc(var(--radius) * 1.5); padding: 0.4rem 0.6rem; font-size: 0.9rem; }
  .stage { height: 62vh; min-height: 20rem; border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); overflow: hidden; }
  .hint { color: var(--muted); font-size: 0.85rem; margin: 0; }
  .legend { list-style: none; display: flex; flex-wrap: wrap; gap: 0.25rem 1rem; padding: 0; margin: 0; font-size: 0.85rem; }
  .legend li { display: flex; align-items: center; gap: 0.3rem; }
  .lists table, .pts { border-collapse: collapse; width: 100%; }
  th, td { text-align: left; padding: 0.35rem 0.5rem; border-bottom: 1px solid var(--divider); font-size: 0.85rem; font-weight: normal; vertical-align: middle; }
  thead th { font-weight: 600; color: var(--muted); font-size: 0.75rem; }
  tbody th { font-weight: 600; }
  tr.sel { background: var(--accent-soft); }
  .acts { display: flex; gap: 0.25rem; flex-wrap: wrap; }
  .acts button { padding: 0.15rem 0.45rem; }
  a { color: var(--accent); }
  .two { display: grid; grid-template-columns: 1fr 1fr; gap: 0.5rem; }
  .links { display: flex; flex-direction: column; gap: 0.25rem; font-size: 0.9rem; }
  .pts caption { text-align: left; font-size: 0.8rem; color: var(--muted); padding-bottom: 0.2rem; }
  .pts input { width: 5rem; padding: 0.15rem 0.25rem; }
  .pts td, .pts th { padding: 0.2rem 0.25rem; }
</style>
