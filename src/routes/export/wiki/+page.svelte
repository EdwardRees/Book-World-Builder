<script lang="ts">
  import { untrack } from 'svelte';
  import { canPickFolder, open, save } from '$lib/dialogs';
  import { ensureExt, isWebSave, type SaveTarget } from '$lib/files';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { BUILTIN_THEMES, type ThemeDef } from '$lib/themes';
  import { chapterRefLabel, groupByBook, typeLabel } from '$lib/world';
  import { filterStatuses, horizonFor, plural, sizeLabel, type HorizonMode } from '$lib/publish';
  import type { BookSummary, WikiExportResult, WikiSiteOptions, WikiSiteReport, WorldChapter } from '$lib/types';

  const worldId = $derived(manuscript.book?.world_id ?? null);

  let books = $state<BookSummary[]>([]);
  let chapters = $state<WorldChapter[]>([]);
  let themes = $state<ThemeDef[]>(BUILTIN_THEMES);
  let mode = $state<HorizonMode>('book');
  let bookId = $state('');
  let chapterId = $state('');
  let includeRelationships = $state(true);
  let includeTimeline = $state(true);
  let includeStates = $state(false);
  let theme = $state('light');

  let report = $state<WikiSiteReport | null>(null);
  let busy = $state(false);
  let exporting = $state(false);
  let error = $state<string | null>(null);
  let result = $state<WikiExportResult | null>(null);
  let filter = $state('');
  let revealBusy = $state<string | null>(null);
  let loadedFor = '';
  let ticket = 0;

  const groups = $derived(groupByBook(chapters));
  const horizon = $derived(horizonFor(mode, bookId, chapterId));
  const options = $derived<WikiSiteOptions | null>(
    horizon ? { horizon, include_states: includeStates, include_relationships: includeRelationships, include_timeline: includeTimeline, theme } : null
  );
  const withheld = $derived(report ? report.entries.filter((e) => !e.included) : []);
  const rows = $derived(report ? filterStatuses(report.entries, filter, true) : []);
  const chapterLabel = (id: string | null) => {
    const c = chapters.find((x) => x.id === id);
    return c ? `${c.book_title}, ${chapterRefLabel(c)}` : '';
  };

  async function loadWorld(id: string) {
    try {
      await manuscript.flush();
      const [b, c, t] = await Promise.all([data.listBooks(id), data.listWorldChapters(id), data.listThemes().catch(() => null)]);
      books = b;
      chapters = c;
      if (t) themes = [...BUILTIN_THEMES, ...t.themes];
      const active = manuscript.book?.book_id;
      bookId = b.find((x) => x.book_id === active)?.book_id ?? b[b.length - 1]?.book_id ?? '';
      chapterId = c.find((x) => x.book_id === bookId)?.id ?? c[0]?.id ?? '';
      error = null;
    } catch (e) {
      error = String(e);
    }
  }
  $effect(() => {
    const id = worldId;
    if (id && id !== loadedFor) {
      loadedFor = id;
      untrack(() => void loadWorld(id));
    }
  });

  async function refresh() {
    const id = worldId;
    const o = options;
    if (!id || !o) {
      report = null;
      return;
    }
    const mine = ++ticket;
    busy = true;
    try {
      const r = await data.wikiSitePreview(id, o);
      if (mine === ticket) {
        report = r;
        error = null;
      }
    } catch (e) {
      if (mine === ticket) {
        report = null;
        error = String(e);
      }
    } finally {
      if (mine === ticket) busy = false;
    }
  }
  // Any change to the horizon or options redraws the preview; the old result would mislead.
  $effect(() => {
    void worldId;
    void JSON.stringify(options);
    untrack(() => {
      result = null;
      void refresh();
    });
  });

  async function setReveal(entryId: string, value: string) {
    revealBusy = entryId;
    error = null;
    try {
      await data.setEntryReveal(entryId, value || null);
      await refresh();
    } catch (e) {
      error = String(e);
    } finally {
      revealBusy = null;
    }
  }

  const folderOk = canPickFolder();
  /** The last export was a browser download, not a folder or file on disk. */
  let downloaded = $state(false);

  async function run(dest: SaveTarget | null) {
    const id = worldId;
    const o = options;
    if (!dest || !id || !o) return;
    exporting = true;
    error = null;
    result = null;
    try {
      await manuscript.flush();
      downloaded = isWebSave(dest);
      result = await data.exportWikiSite(id, dest, o);
    } catch (e) {
      error = String(e);
    } finally {
      exporting = false;
    }
  }
  async function toFolder() {
    try {
      const dest = await open({ directory: true, multiple: false, canCreateDirectories: true, title: 'Choose a new or empty folder for the wiki' });
      await run(typeof dest === 'string' ? dest : null);
    } catch (e) {
      error = String(e);
    }
  }
  async function toZip() {
    try {
      const dest = await save({ defaultPath: 'wiki.zip', filters: [{ name: 'Zip archive', extensions: ['zip'] }] });
      await run(dest ? ensureExt(dest, 'zip') : null);
    } catch (e) {
      error = String(e);
    }
  }
  const cannotExport = $derived(!options || !report || busy || exporting);
</script>

<main>
  <p class="crumb"><a href="/export">&larr; Export</a></p>
  <h1>Publish wiki</h1>
  <p class="lead">Write the world wiki as {folderOk ? 'a folder of plain web pages (or one .zip)' : 'a .zip of plain web pages'} that a reader can open offline. You choose a
    <strong>spoiler horizon</strong>: entries revealed after it, and everything that only they would show, are left out
    completely. Links to left-out entries become plain text. Nothing is sent anywhere; hosting the files is up to you.</p>

  <div aria-live="polite">
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    {#if result}
      <div class="ok" role="status">
        <p><strong>{downloaded ? 'Downloaded' : 'Saved'}</strong> {plural(result.files, 'file')} ({sizeLabel(result.bytes)}) as a {result.kind} {downloaded ? 'called' : 'to'} <code>{result.path}</code>{downloaded ? ' (look in your Downloads folder)' : ''}.
          {plural(result.included, 'entry', 'entries')} published, {result.withheld} left out.
          {result.kind === 'folder' ? 'Open index.html in the folder.' : 'Unzip it and open index.html.'}</p>
        {#if result.warnings.length}<ul>{#each result.warnings as w}<li>{w}</li>{/each}</ul>{/if}
      </div>
    {/if}
  </div>

  <form onsubmit={(e) => e.preventDefault()}>
    <fieldset>
      <legend>Spoiler horizon</legend>
      <label class="inline"><input type="radio" name="horizon" value="everything" bind:group={mode} /> Everything (no spoiler control)</label>
      <label class="inline"><input type="radio" name="horizon" value="book" bind:group={mode} /> Through the end of a book</label>
      <label class="indent">Book
        <select bind:value={bookId} disabled={mode !== 'book'} aria-label="Book">
          {#each books as b (b.book_id)}<option value={b.book_id}>{b.title}</option>{/each}
        </select>
      </label>
      <label class="inline"><input type="radio" name="horizon" value="chapter" bind:group={mode} /> Through a chapter (inclusive)</label>
      <label class="indent">Chapter
        <select bind:value={chapterId} disabled={mode !== 'chapter'} aria-label="Chapter">
          {#each groups as g (g.book_id)}
            <optgroup label={g.book_title}>
              {#each g.items as c (c.id)}<option value={c.id}>{chapterRefLabel(c)}</option>{/each}
            </optgroup>
          {/each}
        </select>
      </label>
      <p class="muted">Order is story order: books by their order in the series, then chapters. An entry with no reveal point is always published.</p>
    </fieldset>

    <fieldset>
      <legend>Include</legend>
      <label class="inline"><input type="checkbox" bind:checked={includeRelationships} /> Relationships and group memberships (as of the horizon; ended ones appear as “former”)</label>
      <label class="inline"><input type="checkbox" bind:checked={includeTimeline} /> Timeline (only events linked to a chapter at or before the horizon)</label>
      <label class="inline"><input type="checkbox" bind:checked={includeStates} aria-describedby="states-help" /> Per-book entry states</label>
      <p id="states-help" class="muted">These are your own notes on how each entry stands in each book, and may hold spoilers. Off unless you want readers to see them.
        Author notes, membership notes and private fields are never published.</p>
      <label class="inline">Theme
        <select bind:value={theme} aria-label="Theme">
          {#each themes as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
        </select>
      </label>
    </fieldset>
  </form>

  <section aria-labelledby="preview-h" class="preview">
    <h2 id="preview-h">Preview</h2>
    {#if !options}
      <p class="muted">Choose a {mode === 'book' ? 'book' : 'chapter'} above.</p>
    {:else if !report}
      <p class="muted" role="status">{busy ? 'Working out what would be published…' : 'No preview yet.'}</p>
    {:else}
      <p role="status" aria-live="polite" class="counts">
        Covers the story up to <strong>{report.horizon_label}</strong>.
        <strong>{plural(report.included, 'entry', 'entries')}</strong> published,
        <strong>{report.withheld}</strong> left out{busy ? ' (updating…)' : ''}.
      </p>
      <ul class="stats">
        {#if includeRelationships}
          <li>{report.relationships_included} of {report.relationships_included + report.relationships_withheld} relationships and
            {report.memberships_included} of {report.memberships_included + report.memberships_withheld} memberships</li>
        {/if}
        {#if includeTimeline}<li>{report.events_included} of {report.events_included + report.events_withheld} timeline events</li>{/if}
        {#if includeStates}<li>{plural(report.states_included, 'per-book state')}</li>{/if}
        <li>{plural(report.pages, 'page')}, about {sizeLabel(report.bytes)}</li>
      </ul>
      {#if report.warnings.length}
        <div class="warn" role="note">
          <ul>{#each report.warnings as w}<li>{w}</li>{/each}</ul>
          {#if report.name_mentions.length}
            <details>
              <summary>Where left-out names still appear</summary>
              <ul>
                {#each report.name_mentions as m (m.withheld_name)}
                  <li><strong>{m.withheld_name}</strong> is named on: {m.pages.join(', ')}</li>
                {/each}
              </ul>
            </details>
          {/if}
        </div>
      {/if}
      {#if withheld.length}
        <details>
          <summary>{plural(withheld.length, 'entry', 'entries')} left out (names are shown to you only)</summary>
          <ul class="names">
            {#each withheld as e (e.id)}
              <li>{e.name} <span class="muted">({typeLabel(e.type)}{e.reveal_chapter_id ? `, revealed at ${chapterLabel(e.reveal_chapter_id)}` : ''})</span></li>
            {/each}
          </ul>
        </details>
      {/if}
    {/if}
  </section>

  <section aria-labelledby="reveal-h" class="reveal">
    <h2 id="reveal-h">Reveal points</h2>
    <p class="muted">Choose the chapter where each entry becomes public. “Always visible” publishes it at every horizon. Changing one saves at once and updates the preview.</p>
    {#if report}
      <label class="filter">Filter entries
        <input type="search" bind:value={filter} placeholder="Name or type" />
      </label>
      <p class="muted" role="status" aria-live="polite">{rows.length} of {report.entries.length} entries</p>
      {#if rows.length}
        <table>
          <caption class="sr-only">Entries and the chapter where each is revealed</caption>
          <thead><tr><th scope="col">Entry</th><th scope="col">Type</th><th scope="col">Published here</th><th scope="col">Revealed at</th></tr></thead>
          <tbody>
            {#each rows as e (e.id)}
              <tr>
                <th scope="row">{e.name}</th>
                <td>{typeLabel(e.type)}</td>
                <td>{e.included ? 'Yes' : 'No'}</td>
                <td>
                  <select aria-label="Reveal chapter for {e.name}" value={e.reveal_chapter_id ?? ''} disabled={revealBusy === e.id}
                    onchange={(ev) => void setReveal(e.id, ev.currentTarget.value)}>
                    <option value="">Always visible</option>
                    {#each groups as g (g.book_id)}
                      <optgroup label={g.book_title}>
                        {#each g.items as c (c.id)}<option value={c.id}>{chapterRefLabel(c)}</option>{/each}
                      </optgroup>
                    {/each}
                  </select>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    {:else}
      <p class="muted">Available once the preview has loaded.</p>
    {/if}
  </section>

  <div class="row actions">
    {#if folderOk}
      <button class="primary" type="button" disabled={cannotExport} onclick={() => void toFolder()}>{exporting ? 'Exporting…' : 'Export to a folder…'}</button>
      <button type="button" disabled={cannotExport} onclick={() => void toZip()}>Export as .zip…</button>
      <span class="muted">A folder must be new or empty; nothing is overwritten.</span>
    {:else}
      <button class="primary" type="button" disabled={cannotExport} onclick={() => void toZip()}>{exporting ? 'Exporting…' : 'Download as .zip'}</button>
      <span class="muted">Unzip it and open index.html, or upload the unzipped files to any web host.</span>
    {/if}
  </div>
</main>

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem 3rem; max-width: 56rem; }
  h1 { margin: 0 0 0.5rem; font-size: 1.4rem; }
  h2 { margin: 0 0 0.3rem; font-size: 1rem; }
  .crumb { margin: 0 0 0.5rem; }
  .lead, p { margin: 0.3rem 0; }
  .muted { color: var(--muted); font-size: 0.85rem; }
  fieldset { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); margin: 1rem 0; padding: calc(0.6rem * var(--density)) calc(0.9rem * var(--density)) calc(0.8rem * var(--density)); }
  legend { font-weight: 600; padding: 0 0.3rem; }
  label.inline { display: flex; gap: 0.5rem; align-items: baseline; padding: 0.15rem 0; }
  label.indent { display: flex; gap: 0.5rem; align-items: baseline; padding: 0.1rem 0 0.4rem 1.6rem; }
  select, input[type='search'] { background: var(--bg); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.25rem 0.4rem; font: inherit; max-width: 100%; }
  .row { display: flex; gap: 0.6rem; align-items: center; flex-wrap: wrap; }
  .actions { margin-top: 1.2rem; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.7rem; cursor: pointer; font: inherit; }
  button:disabled { opacity: 0.55; cursor: not-allowed; }
  button.primary { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  .preview, .reveal { margin-top: 1.5rem; }
  .stats { margin: 0.2rem 0 0.6rem; padding-left: 1.2rem; }
  .names { margin: 0.3rem 0; padding-left: 1.2rem; }
  .warn { margin: 0.6rem 0; padding: 0.5rem 0.9rem; border-left: 3px solid var(--accent); background: var(--accent-soft); }
  .warn ul { margin: 0.2rem 0; padding-left: 1.1rem; }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); }
  .ok { border-left: 3px solid var(--accent); background: var(--accent-soft); padding: 0.5rem 0.9rem; margin: 0.6rem 0; }
  .ok ul { margin: 0.2rem 0 0; }
  code { word-break: break-all; }
  .filter { display: flex; gap: 0.5rem; align-items: baseline; margin: 0.4rem 0; }
  table { border-collapse: collapse; width: 100%; margin-top: 0.4rem; }
  th, td { text-align: left; padding: 0.3rem 0.5rem; border-bottom: 1px solid var(--divider); font-weight: normal; }
  thead th { font-weight: 600; }
  tbody th { font-weight: 600; }
  .sr-only { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0; }
</style>
