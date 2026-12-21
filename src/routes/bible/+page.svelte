<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { save } from '$lib/dialogs';
  import { ensureExt, savedWhere } from '$lib/files';
  import { BIBLE_CSV_NAME, bibleTable, bibleText, cellFor, cellState, cellSummary, filterBible, sortBible, type BibleSortKey, type SortDir } from '$lib/bible';
  import { ENTRY_TYPES, chapterRefLabel, typeLabel } from '$lib/world';
  import type { EntryType, SeriesBible } from '$lib/types';

  const worldId = $derived(manuscript.book?.world_id ?? null);

  let bible = $state<SeriesBible | null>(null);
  let error = $state<string | null>(null);
  let type = $state<EntryType | 'all'>('all');
  let query = $state('');
  let sortKey = $state<BibleSortKey>('name');
  let sortDir = $state<SortDir>('asc');

  const rows = $derived(bible ? sortBible(filterBible(bible.rows, type, query), sortKey, sortDir) : []);
  const bookTitle = (id: string) => bible?.books.find((b) => b.book_id === id)?.title ?? '';

  /** Loads a world's bible; an answer that arrives after a switch to another world is dropped. */
  async function load(id: string) {
    try {
      const b = await data.seriesBible(id);
      if (worldId !== id) return;
      bible = b;
      error = null;
    } catch (e) {
      if (worldId === id) error = String(e);
    }
  }
  onMount(async () => {
    try { await manuscript.flush(); } catch {}
  });
  // Another world: the old world's table and notices go at once rather than showing until the new one loads.
  let loadedWorld: string | null = null;
  $effect(() => {
    const w = worldId;
    if (!w) return;
    untrack(() => {
      if (loadedWorld && loadedWorld !== w) { bible = null; error = null; notice = null; saveError = null; }
      loadedWorld = w;
      void load(w);
    });
  });

  function sortBy(key: BibleSortKey) {
    if (sortKey === key) sortDir = sortDir === 'asc' ? 'desc' : 'asc';
    else { sortKey = key; sortDir = 'asc'; }
  }
  let notice = $state<string | null>(null);
  let saveError = $state<string | null>(null);
  let busy = $state(false);

  async function exportCsv() {
    if (!bible) return;
    busy = true;
    notice = null;
    saveError = null;
    try {
      let dest = await save({ defaultPath: BIBLE_CSV_NAME, filters: [{ name: 'CSV (spreadsheet)', extensions: ['csv'] }] });
      if (!dest) return;
      dest = ensureExt(dest, 'csv');
      const { header, body } = bibleTable(bible, rows);
      const bytes = await data.exportBibleCsv(dest, header, body);
      notice = `Saved ${rows.length} ${rows.length === 1 ? 'entry' : 'entries'} (${Math.max(1, Math.round(bytes / 1024))} KB) ${savedWhere(dest)}`;
    } catch (e) {
      saveError = String(e instanceof Error ? e.message : e);
    } finally {
      busy = false;
    }
  }

  async function copyText() {
    if (!bible) return;
    notice = null;
    saveError = null;
    try {
      await navigator.clipboard.writeText(bibleText(bible, rows));
      notice = `Copied ${rows.length} ${rows.length === 1 ? 'entry' : 'entries'} as tab-separated text.`;
    } catch {
      saveError = 'Could not use the clipboard. Use Export CSV instead.';
    }
  }

  const ariaSort =(key: BibleSortKey) => (sortKey === key ? (sortDir === 'asc' ? 'ascending' : 'descending') : 'none');
  const arrow = (key: BibleSortKey) => (sortKey === key ? (sortDir === 'asc' ? ' ▲' : ' ▼') : '');
</script>

<main>
  <h1>Series bible</h1>
  <p class="lead">Every entry against every book: its role and status in that book (from each entry's “Per book” section) and how often it is mentioned there. Open an entry to record or change a state.</p>

  <div class="controls">
    <label>Type
      <select bind:value={type}>
        <option value="all">All types</option>
        {#each ENTRY_TYPES as t (t.type)}<option value={t.type}>{t.plural}</option>{/each}
      </select>
    </label>
    <label>Search names, aliases, roles and statuses
      <input type="search" bind:value={query} placeholder="e.g. Ferrywoman or missing" />
    </label>
    <span class="count" role="status" aria-live="polite">{bible ? `${rows.length} of ${bible.rows.length} entries` : ''}</span>
    <span class="actions">
      <button type="button" onclick={exportCsv} disabled={!bible || rows.length === 0 || busy}>Export CSV…</button>
      <button type="button" onclick={copyText} disabled={!bible || rows.length === 0}>Copy as text</button>
    </span>
  </div>
  {#if notice}<p class="notice" role="status">{notice}</p>{/if}
  {#if saveError}<p class="problem" role="alert">{saveError}</p>{/if}

  {#if error}
    <p class="problem" role="alert">{error}</p>
  {:else if !bible}
    <p class="hint">Loading…</p>
  {:else if bible.rows.length === 0}
    <p class="hint">No entries yet. Create entries in <a href="/world">World</a> and they will appear here.</p>
  {:else if rows.length === 0}
    <p class="hint">No entries match.</p>
  {:else}
    <div class="scroll">
      <table>
        <caption class="visually-hidden">Entries by book. Each book column gives the entry's role and status there and its mention count.</caption>
        <thead>
          <tr>
            <th scope="col" aria-sort={ariaSort('name')}>
              <button type="button" class="sort" onclick={() => sortBy('name')}>Entry{arrow('name')}</button>
            </th>
            <th scope="col" aria-sort={ariaSort('first')}>
              <button type="button" class="sort" onclick={() => sortBy('first')}>First appearance{arrow('first')}</button>
            </th>
            {#each bible.books as b (b.book_id)}<th scope="col">{b.series_order}. {b.title}</th>{/each}
          </tr>
        </thead>
        <tbody>
          {#each rows as r (r.entry_id)}
            <tr data-entry={r.entry_id}>
              <th scope="row">
                <a href={`/world?entry=${encodeURIComponent(r.entry_id)}`}>{r.name}</a>
                <span class="type">{typeLabel(r.type)}</span>
              </th>
              <td data-col="first">
                {#if r.first}
                  {#if bible.books.length > 1}{bookTitle(r.first.book_id)}, {/if}{chapterRefLabel(r.first)}
                {:else}<span class="none">Not mentioned</span>{/if}
              </td>
              {#each bible.books as b (b.book_id)}
                {@const c = cellFor(r, b.book_id)}
                <td data-book={b.book_id} title={cellSummary(c)}>
                  {#if c}
                    {#if cellState(c)}<span class="state">{cellState(c)}</span>{:else if c.has_summary}<span class="state">summary only</span>{/if}
                    <span class="n">{c.mention_count === 0 ? 'not mentioned' : `${c.mention_count} ${c.mention_count === 1 ? 'mention' : 'mentions'}`}</span>
                  {:else}<span class="none" aria-label="Not mentioned, no state">–</span>{/if}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</main>

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem; min-width: 0; }
  h1 { margin-top: 0; }
  .lead { color: var(--muted); max-width: 45rem; }
  .controls { display: flex; gap: 1rem; flex-wrap: wrap; align-items: end; margin: 1rem 0; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  input, select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; }
  input[type='search'] { min-width: 18rem; }
  .count { color: var(--muted); font-size: 0.85rem; }
  .actions { display: flex; gap: 0.5rem; margin-left: auto; }
  .actions button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.7rem; color: var(--fg); cursor: pointer; }
  .actions button:disabled { opacity: 0.5; cursor: default; }
  .notice { color: var(--muted); font-size: 0.85rem; margin: 0 0 0.5rem; }
  .hint { color: var(--muted); }
  .hint a { color: var(--accent); }
  .problem { color: var(--danger, #b3261e); }
  .scroll { overflow-x: auto; }
  table { border-collapse: collapse; width: 100%; font-size: 0.9rem; }
  th, td { border: 1px solid var(--divider); padding: 0.4rem 0.6rem; text-align: left; vertical-align: top; }
  thead th { background: var(--surface); position: sticky; top: 0; }
  tbody th { font-weight: 500; background: var(--surface); }
  tbody th a { color: var(--accent); }
  .type { display: block; font-size: 0.75rem; color: var(--muted); }
  .sort { background: none; border: none; padding: 0; font: inherit; font-weight: 600; color: var(--fg); cursor: pointer; text-align: left; }
  .sort:hover { text-decoration: underline; }
  .state { display: block; }
  .n, .none { color: var(--muted); font-size: 0.8rem; }
  .visually-hidden { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
  @media print {
    .controls, .lead, .notice { display: none; }
    main { overflow: visible; padding: 0; }
    thead th { position: static; }
    th, td { padding: 0.15rem 0.35rem; font-size: 0.75rem; }
    tbody th a { color: inherit; text-decoration: none; }
  }
</style>
