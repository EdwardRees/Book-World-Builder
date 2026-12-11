<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import { goto } from '$app/navigation';
  import { data } from '$lib/data';
  import { manuscript, chapterLabel } from '$lib/stores/manuscript.svelte';
  import { settings } from '$lib/stores/settings.svelte';
  import { barPercent, filterChapters, parsePovFilter, parseStatusFilter } from '$lib/chapterDashboard';
  import { keepLeftBehind, takeLeftBehind } from '$lib/chapterLeftovers';
  import { statusCounts, totalWords } from '$lib/progress';
  import type { ChapterOverview, ChapterStatus, EntrySummary } from '$lib/types';

  const STATUSES: ChapterStatus[] = ['draft', 'revising', 'final'];
  const IDLE_MS = 700;

  let rows = $state<ChapterOverview[]>([]);
  let characters = $state<EntrySummary[]>([]);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  /** Unsaved or failed summary text by chapter id. */
  let drafts = $state<Record<string, string>>({});
  let cardErrors = $state<Record<string, string>>({});
  const timers = new Map<string, ReturnType<typeof setTimeout>>();
  let queue: Promise<unknown> = Promise.resolve();
  let loadSeq = 0;
  let leavingBook: string | null = null;
  /** Labels of the chapters shown, so a failed save can still name its chapter after the rows are gone. */
  let labels: Record<string, string> = {};

  const bookId = $derived(manuscript.book?.book_id ?? null);
  const worldId = $derived(manuscript.book?.world_id ?? null);

  $effect(() => {
    const b = bookId;
    const w = worldId;
    untrack(() => {
      // The old book's rows go at once (and its unsaved edits are saved or kept), not after the flush and reload.
      const leaving = leavingBook;
      leavingBook = b;
      rows = [];
      characters = [];
      loading = true;
      loadError = null;
      void flushLeaving(leaving);
      void load(b, w);
    });
  });

  async function load(b: string | null, w: string | null) {
    const seq = ++loadSeq;
    loadError = null;
    try { await manuscript.flush(); } catch { /* a failed save shows through the store's own error */ }
    if (seq !== loadSeq) return;
    if (!b) { rows = []; loading = false; return; }
    loading = true;
    try {
      const [r, c] = await Promise.all([
        data.listChapterOverview(b),
        w ? data.listEntries(w, 'character') : Promise.resolve([] as EntrySummary[])
      ]);
      if (seq !== loadSeq) return;
      rows = r;
      characters = c;
      labels = Object.fromEntries(r.map((x) => [x.id, label(x)]));
      for (const [id, item] of takeLeftBehind(b, r.map((x) => x.id))) {
        drafts[id] = item.text;
        cardErrors[id] = `Your last edit to ${item.label} could not be saved${item.reason ? `: ${item.reason}` : ''}. Your text is kept here; try again.`;
      }
    } catch (e) {
      if (seq !== loadSeq) return;
      loadError = String(e);
    } finally {
      if (seq === loadSeq) loading = false;
    }
  }

  const knownIds = $derived(new Set(characters.map((c) => c.id)));
  const povName = (id: string | null) => characters.find((c) => c.id === id)?.name ?? '';
  const povOptions = $derived(
    characters.filter((c) => rows.some((r) => r.pov_entry_id === c.id))
  );
  /** The remembered POV filter, or 'all' when it names someone not among the current options. */
  const effectivePov = $derived(
    settings.chaptersPov === 'all' || settings.chaptersPov === 'none' || povOptions.some((c) => c.id === settings.chaptersPov)
      ? settings.chaptersPov : 'all'
  );
  const shown = $derived(filterChapters(rows, settings.chaptersStatus, effectivePov, knownIds));
  const counts = $derived(statusCounts(rows));
  const total = $derived(totalWords(rows));
  const maxWords = $derived(Math.max(0, ...rows.map((r) => r.word_count)));
  const filtered = $derived(settings.chaptersStatus !== 'all' || settings.chaptersPov !== 'all');
  const n = (x: number) => x.toLocaleString();
  const label = (r: ChapterOverview) => chapterLabel(r);

  function setError(id: string, msg: string | null) {
    if (msg) cardErrors[id] = msg;
    else delete cardErrors[id];
  }
  const patchRow = (id: string, patch: Partial<ChapterOverview>) => {
    rows = rows.map((r) => (r.id === id ? { ...r, ...patch } : r));
  };
  /** Runs saves one at a time so two cards never race the store's single pending slot. */
  const enqueue = <T,>(fn: () => Promise<T>): Promise<T> => {
    const p = queue.then(fn, fn);
    queue = p.catch(() => {});
    return p;
  };

  /** Saves a patch for one chapter; true when it was accepted. */
  function save(id: string, patch: { summary?: string; pov_entry_id?: string | null }): Promise<boolean> {
    return enqueue(async () => {
      if (!(await manuscript.commitBreakdown(id, patch))) {
        setError(id, 'Could not save this change. Your text is kept here; try again.');
        return false;
      }
      setError(id, null);
      patchRow(id, patch.summary !== undefined ? { summary_text: patch.summary } : { pov_entry_id: patch.pov_entry_id ?? null });
      return true;
    });
  }

  async function commitSummary(id: string): Promise<boolean> {
    const t = timers.get(id);
    if (t) clearTimeout(t);
    timers.delete(id);
    const text = drafts[id];
    if (text === undefined) return true;
    const ok = await save(id, { summary: text });
    if (ok && drafts[id] === text) delete drafts[id];
    return ok;
  }

  async function commitAll(): Promise<boolean> {
    const oks = await Promise.all(Object.keys(drafts).map(commitSummary));
    await manuscript.flushBreakdown();
    return oks.every(Boolean);
  }

  function onInput(id: string, v: string) {
    drafts[id] = v;
    setError(id, null);
    const t = timers.get(id);
    if (t) clearTimeout(t);
    timers.set(id, setTimeout(() => void commitSummary(id), IDLE_MS));
  }

  async function setStatus(id: string, status: ChapterStatus, el: HTMLSelectElement) {
    setError(id, null);
    const before = shown.map((r) => r.id);
    try {
      await manuscript.updateMeta(id, { status });
      patchRow(id, { status });
      void keepFocus(id, before);
    } catch (e) {
      setError(id, `Could not change the status: ${String(e)}`);
      el.value = rows.find((r) => r.id === id)?.status ?? el.value;
    }
  }

  async function setPov(id: string, el: HTMLSelectElement) {
    const before = shown.map((r) => r.id);
    const ok = await save(id, { pov_entry_id: el.value === '' ? null : el.value });
    if (ok) void keepFocus(id, before);
    else {
      const cur = rows.find((r) => r.id === id)?.pov_entry_id;
      el.value = cur && knownIds.has(cur) ? cur : '';
    }
  }

  async function openChapter(id: string) {
    if (!(await commitAll())) return;
    await manuscript.open(id);
    await goto('/write');
  }

  function clearFilters() {
    void settings.setChaptersStatus('all');
    void settings.setChaptersPov('all');
  }

  /** Saves unsaved summaries on leaving a book or the page; any that fail are kept for the next time Chapters shows that book. */
  async function flushLeaving(bookOf: string | null) {
    const ids = Object.keys(drafts);
    const names = { ...labels };
    await commitAll();
    for (const id of ids) {
      const text = drafts[id];
      if (text === undefined) continue;
      if (bookOf) keepLeftBehind(id, { bookId: bookOf, label: names[id] ?? 'this chapter', text, reason: manuscript.error ?? '' });
      delete drafts[id];
      delete cardErrors[id];
    }
  }

  /** After an edit may have removed a card from the filtered view, keeps keyboard focus: next card, else previous, else the filter bar. */
  async function keepFocus(id: string, before: string[]) {
    await tick();
    if (shown.some((r) => r.id === id)) return;
    const active = document.activeElement;
    if (active && active !== document.body && document.body.contains(active)) return;
    const i = before.indexOf(id);
    const after = new Set(shown.map((r) => r.id));
    const target = before.slice(i + 1).find((x) => after.has(x)) ?? before.slice(0, i).reverse().find((x) => after.has(x));
    const el = target
      ? document.querySelector<HTMLElement>(`[data-chapter-id="${target}"] button.title`)
      : document.querySelector<HTMLElement>('select[aria-label="Filter by status"]');
    el?.focus();
  }

  onDestroy(() => { void flushLeaving(leavingBook); });
</script>

{#snippet povSelect(r: ChapterOverview)}
  <label class="field">POV
    <select aria-label={`POV of ${label(r)}`} value={r.pov_entry_id && knownIds.has(r.pov_entry_id) ? r.pov_entry_id : ''}
            onchange={(e) => setPov(r.id, e.currentTarget)}>
      <option value="">No POV</option>
      {#each characters as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
    </select>
  </label>
{/snippet}

{#snippet statusSelect(r: ChapterOverview)}
  <label class="field">Status
    <select aria-label={`Status of ${label(r)}`} value={r.status} onchange={(e) => setStatus(r.id, e.currentTarget.value as ChapterStatus, e.currentTarget)}>
      {#each STATUSES as s}<option value={s}>{s}</option>{/each}
    </select>
  </label>
{/snippet}

<main>
  <h1>Chapters</h1>
  {#if loadError}<div class="err" role="alert">Could not load chapters: {loadError}</div>{/if}
  {#if loading}
    <p class="muted">Loading…</p>
  {:else if !loadError}
    <header class="head">
      <p class="totals"><strong>{n(total)}</strong> words · {counts.draft} draft · {counts.revising} revising · {counts.final} final</p>
      <div class="controls">
        <label class="field">Status
          <select aria-label="Filter by status" value={settings.chaptersStatus} onchange={(e) => settings.setChaptersStatus(parseStatusFilter(e.currentTarget.value))}>
            <option value="all">All statuses</option>
            {#each STATUSES as s}<option value={s}>{s}</option>{/each}
          </select>
        </label>
        <label class="field">POV
          <select aria-label="Filter by POV" value={effectivePov} onchange={(e) => settings.setChaptersPov(parsePovFilter(e.currentTarget.value))}>
            <option value="all">All POVs</option>
            {#each povOptions as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
            <option value="none">No POV</option>
          </select>
        </label>
        <div class="layout" role="radiogroup" aria-label="Layout">
          <label><input type="radio" name="chapters-layout" value="cards" checked={settings.chaptersLayout === 'cards'} onchange={() => settings.setChaptersLayout('cards')} /> Cards</label>
          <label><input type="radio" name="chapters-layout" value="list" checked={settings.chaptersLayout === 'list'} onchange={() => settings.setChaptersLayout('list')} /> List</label>
        </div>
      </div>
      <p class="muted" aria-live="polite">{shown.length} of {rows.length} chapters</p>
    </header>

    {#if rows.length === 0}
      <p class="muted">No chapters yet</p>
    {:else if shown.length === 0}
      <p>No chapters match <button type="button" class="link" onclick={clearFilters}>Clear filters</button></p>
    {:else if settings.chaptersLayout === 'list'}
      <ul class="list">
        {#each shown as r (r.id)}
          <li data-testid="chapter-row" data-chapter-id={r.id}>
            <button type="button" class="link title" onclick={() => openChapter(r.id)}>{label(r)}</button>
            <span class="words">{n(r.word_count)} words</span>
            {@render statusSelect(r)}
            {@render povSelect(r)}
            <span class="summary-line" title={r.summary_text ?? ''}>{r.summary_text ?? ''}</span>
            {#if cardErrors[r.id]}<div class="err" role="alert">{cardErrors[r.id]}</div>{/if}
          </li>
        {/each}
      </ul>
    {:else}
      <ul class="cards">
        {#each shown as r (r.id)}
          <li class="card" data-testid="chapter-card" data-chapter-id={r.id}>
            <button type="button" class="link title" onclick={() => openChapter(r.id)}>{label(r)}</button>
            <div class="wordrow">
              <div class="bar" aria-hidden="true"><div class="fill" style:width="{barPercent(r.word_count, maxWords)}%"></div></div>
              <span class="words">{n(r.word_count)} words</span>
            </div>
            <div class="fields">
              {@render statusSelect(r)}
              {@render povSelect(r)}
            </div>
            <label class="field">Summary
              <textarea rows="4" aria-label={`Summary of ${label(r)}`} value={drafts[r.id] ?? r.summary_text ?? ''}
                        oninput={(e) => onInput(r.id, e.currentTarget.value)}
                        onblur={() => commitSummary(r.id)}></textarea>
            </label>
            {#if cardErrors[r.id]}<div class="err" role="alert">{cardErrors[r.id]}</div>{/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</main>

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem 3rem; }
  h1 { margin: 0 0 1rem; font-size: 1.4rem; }
  p { margin: 0.3rem 0; }
  .muted { color: var(--muted); font-size: 0.85rem; }
  .head { margin-bottom: 1rem; }
  .controls { display: flex; gap: 1rem; flex-wrap: wrap; align-items: flex-end; margin: 0.5rem 0; }
  .layout { display: flex; gap: 0.8rem; font-size: 0.9rem; }
  .layout label { flex-direction: row; align-items: center; color: var(--fg); }
  .cards { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(18rem, 1fr)); gap: 1rem; }
  .card { border: 1px solid var(--border); border-radius: var(--radius); background: var(--surface); padding: 0.8rem; display: flex; flex-direction: column; gap: 0.6rem; }
  .fields { display: flex; gap: 0.8rem; flex-wrap: wrap; }
  .wordrow { display: flex; align-items: center; gap: 0.6rem; }
  .bar { flex: 1; height: 0.5rem; border: 1px solid var(--border); border-radius: 999px; background: var(--bg); overflow: hidden; }
  .fill { height: 100%; background: var(--accent); }
  .words { font-size: 0.85rem; color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .list { list-style: none; margin: 0; padding: 0; }
  .list li { display: flex; gap: 0.8rem; align-items: center; flex-wrap: wrap; padding: 0.4rem 0; border-bottom: 1px solid var(--divider); }
  .summary-line { flex: 1 1 12rem; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--muted); font-size: 0.85rem; }
  label.field { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  input, select, textarea { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font: inherit; font-size: 0.9rem; }
  textarea { resize: vertical; }
  .link { background: none; border: 0; padding: 0; color: var(--accent); text-decoration: underline; cursor: pointer; font: inherit; text-align: left; }
  .title { font-weight: 600; }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 0.8rem; border-radius: var(--radius); font-size: 0.85rem; }
</style>
