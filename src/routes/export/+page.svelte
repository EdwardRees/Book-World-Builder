<script lang="ts">
  import { untrack } from 'svelte';
  import { goto } from '$app/navigation';
  import { save } from '@tauri-apps/plugin-dialog';
  import { data } from '$lib/data';
  import { manuscript, chapterLabel } from '$lib/stores/manuscript.svelte';
  import { chapterRefLabel } from '$lib/world';
  import type { ExportOptions, ExportResult, MissingAlt } from '$lib/types';

  const chapters = $derived(manuscript.chapters);
  let selected = $state<string[]>([]);
  let seededFor = '';
  let titlePage = $state(true);
  let toc = $state(false);
  let layout = $state<'manuscript' | 'clean' | 'book'>('manuscript');
  let styleSaved = $state(false);
  let notes = $state<'drop' | 'comments'>('drop');
  let allowMissingAlt = $state(false);

  let allMissing = $state<MissingAlt[]>([]);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let result = $state<ExportResult | null>(null);

  // Start with every chapter ticked once the book has loaded, and again when another book becomes active.
  $effect(() => {
    const id = manuscript.book?.book_id ?? '';
    if (chapters.length && seededFor !== id) {
      selected = chapters.map((c) => c.id);
      seededFor = id;
      result = null;
    }
  });

  // A book with saved style settings exports with them by default; otherwise the standard manuscript layout stays.
  async function loadStyle(id: string) {
    try {
      const st = await data.getBookLayout(id);
      styleSaved = st.saved;
      layout = st.saved ? 'book' : 'manuscript';
    } catch {
      styleSaved = false;
    }
  }
  $effect(() => {
    const id = manuscript.book?.book_id;
    if (id) untrack(() => void loadStyle(id));
  });

  async function refreshMissing() {
    const id = manuscript.book?.book_id;
    if (!id) return;
    try {
      await manuscript.flush();
      allMissing = await data.imagesMissingAlt(id);
    } catch (e) {
      error = String(e);
    }
  }
  $effect(() => {
    if (manuscript.book?.book_id) untrack(() => void refreshMissing());
  });

  const missing = $derived(allMissing.filter((m) => selected.includes(m.chapter_id)));
  const allSelected = $derived(chapters.length > 0 && selected.length === chapters.length);
  const blockedByAlt = $derived(missing.length > 0 && !allowMissingAlt);
  const cannotExport = $derived(busy || selected.length === 0 || blockedByAlt);

  function toggle(id: string, on: boolean) {
    selected = on ? [...selected, id] : selected.filter((s) => s !== id);
  }
  const label = (m: MissingAlt) =>
    chapterRefLabel({ kind: m.chapter_kind, number_label: m.chapter_number_label, title: m.chapter_title });

  async function openChapter(id: string) {
    await manuscript.open(id);
    await goto('/write');
  }

  function fileName(): string {
    const base = (manuscript.book?.title ?? 'book').replace(/[\\/:*?"<>|\u0000-\u001f]/g, ' ').replace(/\s+/g, ' ').trim();
    return `${base || 'book'}.docx`;
  }

  async function doExport() {
    const book = manuscript.book;
    if (!book) return;
    error = null;
    result = null;
    busy = true;
    try {
      await manuscript.flush(); // autosave is debounced; export what is on screen
      let dest = await save({ defaultPath: fileName(), filters: [{ name: 'Word document', extensions: ['docx'] }] });
      if (!dest) return;
      if (!dest.toLowerCase().endsWith('.docx')) dest += '.docx';
      const options: ExportOptions = {
        chapter_ids: allSelected ? null : selected,
        title_page: titlePage, toc, layout, notes, allow_missing_alt: allowMissingAlt
      };
      const r = await data.exportDocx(book.book_id, dest, options);
      if (r.saved) result = r;
      else {
        // Alt text was fixed or broken between the page check and the save; show the current list.
        allMissing = r.missing_alt;
        error = 'Nothing was exported: some images still need alt text (listed below).';
      }
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<main>
  <h1>Export to Word</h1>
  {#if manuscript.book}<p class="lead">Exporting <strong>{manuscript.book.title}</strong> only. Switch books from the header to export another.</p>{/if}
  <p class="lead">Write the book as a Word (.docx) file. Chapter headings use real Heading 1 styles and each chapter
    starts on a new page. Mentions, highlights and other app-only marks are never written.</p>

  <div aria-live="polite">
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    {#if result}
      <div class="ok" role="status">
        <p><strong>Saved</strong> {result.chapters} {result.chapters === 1 ? 'chapter' : 'chapters'}
          ({Math.max(1, Math.round(result.bytes / 1024)).toLocaleString()} KB) to <code>{result.path}</code></p>
        {#if result.warnings.length}
          <ul>{#each result.warnings as w}<li>{w}</li>{/each}</ul>
        {/if}
      </div>
    {/if}
  </div>

  <form onsubmit={(e) => { e.preventDefault(); void doExport(); }}>
    <fieldset>
      <legend>Chapters</legend>
      <div class="row tools">
        <button type="button" onclick={() => (selected = chapters.map((c) => c.id))} disabled={allSelected}>Select all</button>
        <button type="button" onclick={() => (selected = [])} disabled={selected.length === 0}>Select none</button>
        <span class="muted" aria-live="polite">{selected.length} of {chapters.length} selected</span>
      </div>
      {#if chapters.length === 0}
        <p class="muted">No chapters yet.</p>
      {:else}
        <ul class="checks">
          {#each chapters as c (c.id)}
            <li><label class="inline"><input type="checkbox" checked={selected.includes(c.id)}
                  onchange={(e) => toggle(c.id, e.currentTarget.checked)} /> {chapterLabel(c)}
                <span class="muted">{c.word_count.toLocaleString()} words</span></label></li>
          {/each}
        </ul>
      {/if}
    </fieldset>

    <fieldset>
      <legend>Front of the book</legend>
      {#if layout === 'book'}
        <p class="muted">With the Book style layout, the title page, copyright, dedication and other front and back pages come from <a href="/export/style">Book style</a>.</p>
      {:else}
        <label class="inline"><input type="checkbox" bind:checked={titlePage} /> Title page (title, subtitle and author from Book details)</label>
      {/if}
      <label class="inline"><input type="checkbox" bind:checked={toc} aria-describedby="toc-help" /> Table of contents</label>
      <p id="toc-help" class="muted">A Word table-of-contents field built from the chapter headings. It shows a one-line placeholder
        until Word updates it; Word offers to do that when the file opens (answer Yes), or right-click it and choose Update Field.</p>
    </fieldset>

    <fieldset>
      <legend>Layout</legend>
      <label class="inline"><input type="radio" name="layout" value="manuscript" bind:group={layout} />
        Standard manuscript: Times New Roman 12 pt, double spaced, 1 inch margins, first-line indents</label>
      <label class="inline"><input type="radio" name="layout" value="clean" bind:group={layout} />
        Clean: Georgia 11 pt, 1.15 spacing, no indents</label>
      <label class="inline"><input type="radio" name="layout" value="book" bind:group={layout} />
        Book style: page size, margins, fonts, chapter headings and front and back matter from this book’s
        <a href="/export/style">Book style settings</a>{#if !styleSaved} (defaults until you save some){/if}</label>
      <p class="muted">The first two use US Letter pages. Fonts are the ones named; Word substitutes another if they are not installed.</p>
    </fieldset>

    <fieldset>
      <legend>Author notes</legend>
      <label class="inline"><input type="radio" name="notes" value="drop" bind:group={notes} /> Leave them out</label>
      <label class="inline"><input type="radio" name="notes" value="comments" bind:group={notes} />
        Add each chapter’s notes as a Word comment on its heading</label>
    </fieldset>

    {#if missing.length}
      <section class="warn" aria-labelledby="alt-h">
        <h2 id="alt-h"><span aria-hidden="true">⚠</span> Images missing alt text</h2>
        <p>Every image needs alt text before export. Open the chapter, select the image and describe it.</p>
        <ul>
          {#each missing as m (m.chapter_id + m.asset_id + m.reason)}
            <li>
              <button type="button" class="link" onclick={() => openChapter(m.chapter_id)}>{label(m)}</button>
              <span class="muted">{m.reason === 'missing_asset' ? 'image file no longer exists' : (m.file_name ?? 'image')}{m.count > 1 ? ` (${m.count} times)` : ''}</span>
            </li>
          {/each}
        </ul>
        <label class="inline"><input type="checkbox" bind:checked={allowMissingAlt} /> Export anyway, without alt text for these images</label>
      </section>
    {/if}

    <div class="row">
      <button class="primary" type="submit" disabled={cannotExport} aria-describedby="export-help">
        {busy ? 'Exporting…' : 'Export…'}
      </button>
      <span id="export-help" class="muted">
        {#if selected.length === 0}Select at least one chapter.
        {:else if blockedByAlt}Add alt text to the images listed above, or choose “Export anyway”.
        {:else}You will choose where to save the file next.{/if}
      </span>
    </div>
  </form>
</main>

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem 3rem; max-width: 52rem; }
  h1 { margin: 0 0 0.5rem; font-size: 1.4rem; }
  h2 { margin: 0 0 0.3rem; font-size: 1rem; }
  .lead, p { margin: 0.3rem 0; }
  .muted { color: var(--muted); font-size: 0.85rem; }
  fieldset { border: 1px solid var(--border); border-radius: 6px; margin: 1rem 0; padding: 0.6rem 0.9rem 0.8rem; }
  legend { font-weight: 600; padding: 0 0.3rem; }
  label.inline { display: flex; gap: 0.5rem; align-items: baseline; padding: 0.15rem 0; }
  .checks { list-style: none; margin: 0.4rem 0 0; padding: 0; max-height: 16rem; overflow: auto; }
  .row { display: flex; gap: 0.6rem; align-items: center; flex-wrap: wrap; }
  .tools { margin-bottom: 0.3rem; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: 4px; padding: 0.35rem 0.7rem; cursor: pointer; font: inherit; }
  button:disabled { opacity: 0.55; cursor: not-allowed; }
  button.primary { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  button.link { background: none; border: 0; padding: 0; color: var(--accent); text-decoration: underline; text-align: left; }
  .warn { margin: 1rem 0; padding: 0.6rem 0.9rem; border-left: 3px solid var(--accent); background: var(--accent-soft); }
  .warn ul { list-style: none; margin: 0.3rem 0 0.5rem; padding: 0; }
  .warn li { display: flex; gap: 0.5rem; flex-wrap: wrap; padding: 0.1rem 0; }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: 4px; }
  .ok { border-left: 3px solid var(--accent); background: var(--accent-soft); padding: 0.5rem 0.9rem; margin: 0.6rem 0; }
  .ok ul { margin: 0.2rem 0 0; }
  code { word-break: break-all; }
</style>
