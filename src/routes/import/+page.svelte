<script lang="ts">
  import { goto } from '$app/navigation';
  import { open } from '$lib/dialogs';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { bookStyle } from '$lib/stores/bookStyle.svelte';
  import { blockLabel, describeCounts, mergeChapters, needsCheck, splitChapter, summarize, toReview, wordCount, type ReviewChapter } from '$lib/import';
  import type { ChapterKind, ImportPreview } from '$lib/types';

  let preview = $state<ImportPreview | null>(null);
  let chapters = $state<ReviewChapter[]>([]);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let expanded = $state<number | null>(null);
  /** Chosen target book; empty means the active book. */
  let targetId = $state('');
  const effectiveTarget = $derived(manuscript.books.some((b) => b.book_id === targetId) ? targetId : (manuscript.book?.book_id ?? ''));
  const targetBook = $derived(manuscript.books.find((b) => b.book_id === effectiveTarget) ?? null);

  const KINDS: ChapterKind[] = ['front_matter', 'part', 'prologue', 'introduction', 'chapter', 'epilogue', 'back_matter'];

  async function pick() {
    error = null;
    try {
      const path = await open({ multiple: false, filters: [{ name: 'Manuscript', extensions: ['docx', 'odt'] }] });
      if (!path) return;
      busy = true;
      // pictures in the file are stored in the world of the book they will be added to
      const worldId = targetBook?.world_id ?? manuscript.book?.world_id ?? '';
      preview = await data.previewImport(path, worldId);
      chapters = preview.chapters.map(toReview);
      expanded = null;
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function merge(i: number) {
    chapters = [...chapters.slice(0, i - 1), mergeChapters(chapters[i - 1], chapters[i]), ...chapters.slice(i + 1)];
    expanded = null;
  }
  function split(i: number, blockIdx: number) {
    const [a, b] = splitChapter(chapters[i], blockIdx);
    chapters = [...chapters.slice(0, i), a, b, ...chapters.slice(i + 1)];
    expanded = i + 1;
  }
  function discard(i: number) {
    chapters = chapters.filter((_, j) => j !== i);
    expanded = null;
  }

  const included = $derived(chapters.filter((c) => c.include));

  async function commit() {
    if (!preview || !manuscript.book || !effectiveTarget || included.length === 0) return;
    const bookId = effectiveTarget;
    busy = true;
    error = null;
    try {
      await manuscript.flush();
      await data.commitImport({
        bookId,
        sourceName: preview.source_name,
        format: preview.format,
        trackedChangesFound: preview.tracked_changes_found,
        paraDefault: preview.para_default ?? null,
        chapters: included.map((c) => ({
          kind: c.kind, number_label: c.number_label, title: c.title, confidence: c.confidence, content: c.content, notes: c.notes
        }))
      });
      if (bookId !== manuscript.book.book_id) {
        await manuscript.switchBook(bookId); // also opens its first chapter
      } else {
        manuscript.chapters = await data.listChapters(bookId);
        await manuscript.open(manuscript.chapters[0].id);
        await bookStyle.reloadParaDefaults(); // the import may have set the book's paragraph default
      }
      await manuscript.refreshBooks();
      await goto('/write');
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  const sum = $derived(summarize(chapters));
  const skippedCount = $derived(chapters.length - included.length);
</script>

<div class="page">
  <h1>Import a manuscript</h1>
  <p class="lead">Choose a Word (.docx) or OpenDocument (.odt) file. Chapters are found from heading styles and from lines like
    “Chapter 3. The Road”, Part, Prologue and Epilogue. Each item below says why it starts where it does. Review the result before anything is added.</p>

  <button class="primary" onclick={pick} disabled={busy}>{preview ? 'Choose a different file…' : 'Choose file…'}</button>
  {#if error}<p class="err" role="alert">{error}</p>{/if}

  {#if preview}
    <section aria-label="Import review">
      <p><strong>{preview.source_name}</strong> · {sum.included} of {chapters.length} items to import · {sum.words.toLocaleString()} words
        {#if sum.check}· <span class="warn">{sum.check} to check</span>{/if}</p>
      <p class="notice" role="note" data-testid="split-note">{preview.split_note}</p>
      {#if preview.tracked_changes_found}
        <p class="notice" role="note">This file contained tracked changes. All of them were accepted into the text.</p>
      {/if}
      <ul class="found" aria-label="What was found in the file">
        <li>{sum.images} {sum.images === 1 ? 'image' : 'images'} imported</li>
        <li>{sum.tables} {sum.tables === 1 ? 'table' : 'tables'} (kept as lines of text with “ | ” between cells)</li>
        <li>{sum.notes} {sum.notes === 1 ? 'footnote or endnote' : 'footnotes and endnotes'} (numbered under “Notes” at the end of their chapter)</li>
        <li>{sum.comments} {sum.comments === 1 ? 'comment' : 'comments'} (in the author notes of their chapter, not the text)</li>
      </ul>
      {#if sum.missingAlt > 0}
        <p class="notice warnbox" role="note" data-testid="alt-warning">
          {sum.missingAlt} {sum.missingAlt === 1 ? 'image has' : 'images have'} no alt text. Exporting is blocked until each has alt text
          (add it on the Assets page, or in the chapter).</p>
      {/if}
      {#if preview.skipped_images.length}
        <details class="notice warnbox" data-testid="skipped-images">
          <summary>{preview.skipped_images.length} {preview.skipped_images.length === 1 ? 'image was' : 'images were'} not imported</summary>
          <ul>{#each preview.skipped_images as s}<li>{s}</li>{/each}</ul>
        </details>
      {/if}

      <ol class="chapters">
        {#each chapters as c, i (i)}
          <li class:flag={needsCheck(c)} class:skipped={!c.include}>
            <div class="row">
              <label class="include">
                <input type="checkbox" bind:checked={c.include} aria-label="Import “{c.title || c.kind.replace('_', ' ')}”" />
                <span>{c.include ? 'Import' : 'Skipped'}</span>
              </label>
              <select bind:value={c.kind} aria-label="Kind">
                {#each KINDS as k}<option value={k}>{k.replace('_', ' ')}</option>{/each}
              </select>
              {#if c.kind === 'chapter' || c.kind === 'part'}
                <input class="num" placeholder="No." aria-label="Chapter number"
                       value={c.number_label ?? ''} oninput={(e) => (c.number_label = e.currentTarget.value || null)} />
              {/if}
              <input class="title" placeholder="Title" aria-label="Title" bind:value={c.title} />
              <span class="words">{wordCount(c.content).toLocaleString()} w</span>
              <span class="badge" class:low={c.needs_review} title="Detection confidence">
                {c.needs_review ? 'Check' : 'OK'} · {Math.round(c.confidence * 100)}%
              </span>
            </div>
            <p class="reason" data-testid="reason">Starts here: {c.reason}</p>
            {#each c.flags as f}
              <p class="flagline" class:info={f.code === 'skip'} role="note" data-code={f.code}>
                <strong>{f.code === 'skip' ? 'Left out by default' : 'Check'}:</strong> {f.message}</p>
            {/each}
            {#if describeCounts(c).length}
              <ul class="counts" aria-label="Contents of this item">
                {#each describeCounts(c) as d}<li>{d}</li>{/each}
              </ul>
            {/if}
            <div class="row tools">
              <button onclick={() => (expanded = expanded === i ? null : i)} aria-expanded={expanded === i}>
                {expanded === i ? 'Hide text' : 'Show text / split'}</button>
              {#if i > 0}<button onclick={() => merge(i)}>Merge into previous</button>{/if}
              <button class="danger" onclick={() => discard(i)}>Discard</button>
            </div>
            {#if expanded === i}
              <ol class="blocks">
                {#each c.content.content as b, bi}
                  <li class:heading={b.type === 'heading'}>
                    <span class="txt">{blockLabel(b)}</span>
                    {#if bi > 0}<button onclick={() => split(i, bi)}>Start new chapter here</button>{/if}
                  </li>
                {/each}
              </ol>
              {#if c.notes}
                <p class="hint">Author notes that will be created from comments: {c.notes.content.map((n) => n.content?.map((t) => t.text ?? '').join('') ?? '').join(' / ').slice(0, 300)}</p>
              {/if}
            {/if}
          </li>
        {/each}
      </ol>

      <div class="commit">
        {#if manuscript.books.length > 1}
          <label class="target">Add to book
            <select value={effectiveTarget} onchange={(e) => (targetId = e.currentTarget.value)}>
              {#each manuscript.books as b (b.book_id)}<option value={b.book_id}>{b.series_order}. {b.title}</option>{/each}
            </select>
          </label>
        {/if}
        <button class="primary" onclick={commit} disabled={busy || included.length === 0 || !effectiveTarget}>
          Add {included.length} chapters to “{targetBook?.title ?? manuscript.book?.title}”</button>
        <p class="hint">They’re added after that book’s existing chapters. You can edit everything afterwards.
          {#if skippedCount > 0}{skippedCount} {skippedCount === 1 ? 'item is' : 'items are'} left out (tick “Import” to bring {skippedCount === 1 ? 'it' : 'them'} in).{/if}</p>
      </div>
    </section>
  {/if}
</div>

<style>
  .page { flex: 1; overflow: auto; padding: 1.5rem 2rem; max-width: 60rem; }
  h1 { margin-top: 0; }
  .lead { color: var(--muted); max-width: 40rem; }
  .primary { background: var(--accent); color: #fff; border: 0; border-radius: calc(var(--radius) * 1.5); padding: 0.5rem 1rem; cursor: pointer; }
  :global(:root[data-theme='high-contrast']) .primary { color: #000; }
  .primary:disabled { opacity: 0.5; }
  .err { color: #b3261e; }
  .notice { background: var(--surface); border-left: 3px solid var(--accent); padding: 0.5rem 0.75rem; font-size: 0.9rem; }
  .notice.warnbox { border-left-color: #d89a2b; }
  .found { font-size: 0.85rem; color: var(--muted); margin: 0.5rem 0; padding-left: 1.2rem; }
  .warn { color: #b26a00; font-weight: 600; }
  .chapters, .blocks { list-style: none; padding: 0; margin: 1rem 0; }
  .chapters > li { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 2); padding: calc(0.6rem * var(--density)); margin-bottom: 0.6rem; background: var(--surface); }
  .chapters > li.flag { border-color: #d89a2b; }
  .chapters > li.skipped { opacity: 0.75; border-style: dashed; }
  .row { display: flex; gap: 0.5rem; align-items: center; flex-wrap: wrap; }
  .include { display: inline-flex; align-items: center; gap: 0.3rem; font-size: 0.85rem; }
  .tools { margin-top: 0.4rem; }
  .reason { margin: 0.35rem 0 0; font-size: 0.8rem; color: var(--muted); }
  .flagline { margin: 0.3rem 0 0; font-size: 0.85rem; color: #b26a00; }
  .flagline.info { color: var(--muted); }
  .counts { margin: 0.3rem 0 0; padding-left: 1.2rem; font-size: 0.8rem; color: var(--muted); }
  .title { flex: 1; min-width: 10rem; } .num { width: 4rem; }
  input, select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.4rem; }
  input[type='checkbox'] { padding: 0; }
  .row button { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.2rem 0.6rem; cursor: pointer; font-size: 0.85rem; }
  .danger { color: #b3261e; }
  .words { font-size: 0.8rem; color: var(--muted); }
  .badge { font-size: 0.75rem; border: 1px solid var(--divider); border-radius: 99px; padding: 0.1rem 0.5rem; }
  .badge.low { border-color: #d89a2b; color: #b26a00; }
  .blocks { max-height: 18rem; overflow: auto; border-top: 1px solid var(--divider); margin-top: 0.5rem; }
  .blocks li { display: flex; justify-content: space-between; gap: 1rem; padding: 0.25rem 0.3rem; font-size: 0.85rem; border-bottom: 1px dashed var(--divider); }
  .blocks li.heading { background: var(--accent-soft); font-weight: 600; }
  .blocks button { flex-shrink: 0; font-size: 0.75rem; background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); cursor: pointer; }
  .txt { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .commit { position: sticky; bottom: 0; background: var(--bg); padding: 0.75rem 0; }
  .target { display: block; margin-bottom: 0.5rem; }
  .hint { color: var(--muted); font-size: 0.8rem; margin: 0.3rem 0 0; }
</style>
