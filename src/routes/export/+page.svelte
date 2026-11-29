<script lang="ts">
  import { untrack } from 'svelte';
  import { goto } from '$app/navigation';
  import { save } from '$lib/dialogs';
  import { data } from '$lib/data';
  import { inTauri } from '$lib/env';
  import { ensureExt, isWebSave } from '$lib/files';
  import { manuscript, chapterLabel } from '$lib/stores/manuscript.svelte';
  import { chapterRefLabel } from '$lib/world';
  import EReaderPreview from '$lib/components/EReaderPreview.svelte';
  import PrintPreview from '$lib/components/PrintPreview.svelte';
  import type { EpubOptions, EpubPreview, ExportOptions, ExportResult, MissingAlt, PrintDocument } from '$lib/types';

  const chapters = $derived(manuscript.chapters);
  let selected = $state<string[]>([]);
  let seededFor = '';
  let format = $state<'docx' | 'odt' | 'epub' | 'pdf'>('docx');
  let printDoc = $state<PrintDocument | null>(null);
  let printBusy = $state(false);
  let printToc = $state(true);
  let printNumbers = $state(true);
  let preview = $state<EpubPreview | null>(null);
  let previewBusy = $state(false);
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
  /** The last export went to the browser's downloads, not to a chosen folder. */
  let downloaded = $state(false);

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
  // Paper has no alt text, so the gate applies to the file formats only.
  const blockedByAlt = $derived(format !== 'pdf' && missing.length > 0 && !allowMissingAlt);
  const cannotExport = $derived(busy || printBusy || selected.length === 0 || blockedByAlt);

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
    return `${base || 'book'}.${format}`;
  }

  async function showPreview() {
    const book = manuscript.book;
    if (!book) return;
    error = null;
    previewBusy = true;
    try {
      await manuscript.flush();
      preview = await data.epubPreview(book.book_id, allSelected ? null : selected);
    } catch (e) {
      error = String(e);
    } finally {
      previewBusy = false;
    }
  }
  const printOptions = () => ({ chapter_ids: allSelected ? null : selected, toc: printToc, page_numbers: printNumbers });
  async function showPrintPreview() {
    const book = manuscript.book;
    if (!book) return;
    error = null;
    printBusy = true;
    try {
      await manuscript.flush();
      printDoc = await data.printDocument(book.book_id, printOptions());
    } catch (e) {
      error = String(e);
    } finally {
      printBusy = false;
    }
  }
  async function openPrint() {
    const book = manuscript.book;
    if (!book) return;
    error = null;
    printBusy = true;
    try {
      await manuscript.flush();
      await data.openPrintWindow(book.book_id, printOptions());
    } catch (e) {
      error = String(e);
    } finally {
      printBusy = false;
    }
  }
  // A preview of other chapters (or another book, or the other format) would mislead; drop it.
  $effect(() => {
    void selected;
    void format;
    void manuscript.book?.book_id;
    void printToc;
    void printNumbers;
    untrack(() => { preview = null; printDoc = null; });
  });

  async function doExport() {
    const book = manuscript.book;
    if (!book) return;
    if (format === 'pdf') return openPrint();
    error = null;
    result = null;
    busy = true;
    try {
      await manuscript.flush(); // autosave is debounced; export what is on screen
      const filter =
        format === 'epub' ? { name: 'EPUB book', extensions: ['epub'] }
        : format === 'odt' ? { name: 'OpenDocument text', extensions: ['odt'] }
        : { name: 'Word document', extensions: ['docx'] };
      let dest = await save({ defaultPath: fileName(), filters: [filter] });
      if (!dest) return;
      dest = ensureExt(dest, format);
      downloaded = isWebSave(dest);
      const chapter_ids = allSelected ? null : selected;
      let r: ExportResult;
      if (format === 'epub') {
        const options: EpubOptions = { chapter_ids, allow_missing_alt: allowMissingAlt };
        r = await data.exportEpub(book.book_id, dest, options);
      } else {
        const options: ExportOptions = { chapter_ids, title_page: titlePage, toc, layout, notes, allow_missing_alt: allowMissingAlt };
        r = format === 'odt' ? await data.exportOdt(book.book_id, dest, options) : await data.exportDocx(book.book_id, dest, options);
      }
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
  <h1>Export</h1>
  {#if manuscript.book}<p class="lead">Exporting <strong>{manuscript.book.title}</strong> only. Switch books from the header to export another.</p>{/if}
  <p class="lead">Looking to share the world instead? <a href="/export/wiki">Publish wiki</a> writes a spoiler-aware static wiki that readers can browse offline.</p>
  <fieldset class="format">
    <legend>Format</legend>
    <label class="inline"><input type="radio" name="format" value="docx" bind:group={format} /> Word (.docx)</label>
    <label class="inline"><input type="radio" name="format" value="odt" bind:group={format} /> OpenDocument text (.odt)</label>
    <label class="inline"><input type="radio" name="format" value="epub" bind:group={format} /> EPUB e-book (.epub)</label>
    <label class="inline"><input type="radio" name="format" value="pdf" bind:group={format} /> Print / PDF (paged preview, then “Save as PDF” in the print dialog)</label>
  </fieldset>
  {#if format === 'docx'}
    <p class="lead">Write the book as a Word (.docx) file. Chapter headings use real Heading 1 styles and each chapter
      starts on a new page. Mentions, highlights and other app-only marks are never written.</p>
  {:else if format === 'odt'}
    <p class="lead">Write the book as an OpenDocument Text (.odt) file for LibreOffice, Word and other editors. It has the same
      layouts and options as Word: chapter headings use real Heading 1 styles and each chapter starts on a new page. Mentions,
      highlights and other app-only marks are never written.</p>
  {:else if format === 'pdf'}
    <p class="lead">Print the book from this book’s <a href="/export/style">Book style</a> (trim size, mirrored margins, fonts, chapter
      headings, front and back matter). {#if inTauri}A separate window opens with only the book, then the system print dialog, where you choose a
      printer or “Save as PDF”.{:else}Your browser’s print dialog opens with only the book in it, where you choose a printer or “Save as PDF”.
      If nothing opens, allow pop-ups for this site and try again.{/if} The app does not write the PDF itself. See the README for what each platform’s print engine supports.</p>
  {:else}
    <p class="lead">Write the book as a reflowable EPUB 3 file. It uses this book’s <a href="/export/style">Book style</a>
      (font, paragraph style, scene-break symbol, chapter headings, title page, front and back matter); page size and
      margins do not apply to e-readers. Each chapter is its own file, with a table of contents. Author notes are left out.</p>
  {/if}

  <div aria-live="polite">
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    {#if result}
      <div class="ok" role="status">
        <p><strong>{downloaded ? 'Downloaded' : 'Saved'}</strong> {result.chapters} {result.chapters === 1 ? 'chapter' : 'chapters'}
          ({Math.max(1, Math.round(result.bytes / 1024)).toLocaleString()} KB) {downloaded ? 'as' : 'to'} <code>{result.path}</code>{downloaded ? '. Look in your Downloads folder.' : ''}</p>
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

    {#if format === 'pdf'}
    <fieldset>
      <legend>Print options</legend>
      <label class="inline"><input type="checkbox" bind:checked={printToc} /> Table of contents (titles only; page numbers cannot be filled in)</label>
      <label class="inline"><input type="checkbox" bind:checked={printNumbers} /> Running page numbers (only drawn by print engines that support page margin boxes)</label>
    </fieldset>
    {/if}

    {#if format === 'docx' || format === 'odt'}
    <fieldset>
      <legend>Front of the book</legend>
      {#if layout === 'book'}
        <p class="muted">With the Book style layout, the title page, copyright, dedication and other front and back pages come from <a href="/export/style">Book style</a>.</p>
      {:else}
        <label class="inline"><input type="checkbox" bind:checked={titlePage} /> Title page (title, subtitle and author from Book details)</label>
      {/if}
      <label class="inline"><input type="checkbox" bind:checked={toc} aria-describedby="toc-help" /> Table of contents</label>
      {#if format === 'odt'}
        <p id="toc-help" class="muted">A table-of-contents index built from the chapter headings. It shows a one-line placeholder
          until it is updated: in LibreOffice right-click it and choose Update Index (Tools, Update, All Indexes and Tables).</p>
      {:else}
        <p id="toc-help" class="muted">A Word table-of-contents field built from the chapter headings. It shows a one-line placeholder
          until Word updates it; Word offers to do that when the file opens (answer Yes), or right-click it and choose Update Field.</p>
      {/if}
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
      <p class="muted">The first two use US Letter pages. Fonts are the ones named; your word processor substitutes another if they are not installed.</p>
    </fieldset>

    <fieldset>
      <legend>Author notes</legend>
      <label class="inline"><input type="radio" name="notes" value="drop" bind:group={notes} /> Leave them out</label>
      <label class="inline"><input type="radio" name="notes" value="comments" bind:group={notes} />
        Add each chapter’s notes as a {format === 'odt' ? 'comment (annotation)' : 'Word comment'} on its heading</label>
    </fieldset>
    {/if}

    {#if missing.length && format !== 'pdf'}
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
        {#if format === 'pdf'}{printBusy ? 'Opening…' : 'Print / Save as PDF…'}{:else}{busy ? 'Exporting…' : 'Export…'}{/if}
      </button>
      {#if format === 'pdf'}
        <button type="button" onclick={() => void showPrintPreview()} disabled={printBusy || selected.length === 0}>
          {printBusy ? 'Building preview…' : 'Show page preview'}
        </button>
      {/if}
      {#if format === 'epub'}
        <button type="button" onclick={() => void showPreview()} disabled={previewBusy || selected.length === 0}>
          {previewBusy ? 'Building preview…' : 'Preview in e-reader'}
        </button>
      {/if}
      <span id="export-help" class="muted">
        {#if selected.length === 0}Select at least one chapter.
        {:else if blockedByAlt}Add alt text to the images listed above, or choose “Export anyway”.
        {:else if inTauri}You will choose where to save the file next.
        {:else if format === 'pdf'}Your browser’s print dialog opens next: choose a printer, or “Save as PDF”.
        {:else}The file will be saved to your browser’s Downloads folder.{/if}
      </span>
    </div>
  </form>

  {#if format === 'pdf' && printDoc}
    <section aria-labelledby="print-h" class="previewbox">
      <h2 id="print-h">Page preview</h2>
      <PrintPreview doc={printDoc} onprint={() => void openPrint()} printing={printBusy} />
    </section>
  {/if}

  {#if format === 'epub' && preview}
    <section aria-labelledby="preview-h" class="previewbox">
      <h2 id="preview-h">E-reader preview</h2>
      <EReaderPreview pages={preview.pages} css={preview.css} />
    </section>
  {/if}
</main>

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem 3rem; max-width: 52rem; }
  h1 { margin: 0 0 0.5rem; font-size: 1.4rem; }
  h2 { margin: 0 0 0.3rem; font-size: 1rem; }
  .lead, p { margin: 0.3rem 0; }
  .muted { color: var(--muted); font-size: 0.85rem; }
  fieldset { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); margin: 1rem 0; padding: calc(0.6rem * var(--density)) calc(0.9rem * var(--density)) calc(0.8rem * var(--density)); }
  legend { font-weight: 600; padding: 0 0.3rem; }
  label.inline { display: flex; gap: 0.5rem; align-items: baseline; padding: 0.15rem 0; }
  .checks { list-style: none; margin: 0.4rem 0 0; padding: 0; max-height: 16rem; overflow: auto; }
  .row { display: flex; gap: 0.6rem; align-items: center; flex-wrap: wrap; }
  .tools { margin-bottom: 0.3rem; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.7rem; cursor: pointer; font: inherit; }
  button:disabled { opacity: 0.55; cursor: not-allowed; }
  button.primary { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  button.link { background: none; border: 0; padding: 0; color: var(--accent); text-decoration: underline; text-align: left; }
  .warn { margin: 1rem 0; padding: 0.6rem 0.9rem; border-left: 3px solid var(--accent); background: var(--accent-soft); }
  .warn ul { list-style: none; margin: 0.3rem 0 0.5rem; padding: 0; }
  .warn li { display: flex; gap: 0.5rem; flex-wrap: wrap; padding: 0.1rem 0; }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); }
  .ok { border-left: 3px solid var(--accent); background: var(--accent-soft); padding: 0.5rem 0.9rem; margin: 0.6rem 0; }
  .ok ul { margin: 0.2rem 0 0; }
  code { word-break: break-all; }
  .previewbox { margin-top: 1.5rem; }
</style>
