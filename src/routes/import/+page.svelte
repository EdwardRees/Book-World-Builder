<script lang="ts">
  import { goto } from '$app/navigation';
  import { open } from '@tauri-apps/plugin-dialog';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { mergeChapters, splitChapter, textOf, wordCount } from '$lib/import';
  import type { ChapterKind, ImportPreview, ProposedChapter } from '$lib/types';

  let preview = $state<ImportPreview | null>(null);
  let chapters = $state<ProposedChapter[]>([]);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let expanded = $state<number | null>(null);
  /** Chosen target book; empty means the active book. */
  let targetId = $state('');
  const effectiveTarget = $derived(manuscript.books.some((b) => b.book_id === targetId) ? targetId : (manuscript.book?.book_id ?? ''));
  const targetBook = $derived(manuscript.books.find((b) => b.book_id === effectiveTarget) ?? null);

  const KINDS: ChapterKind[] = ['front_matter', 'prologue', 'introduction', 'chapter', 'epilogue', 'back_matter'];

  async function pick() {
    error = null;
    try {
      const path = await open({ multiple: false, filters: [{ name: 'Manuscript', extensions: ['docx', 'odt'] }] });
      if (!path) return;
      busy = true;
      preview = await data.previewImport(path as string);
      chapters = preview.chapters;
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

  async function commit() {
    if (!preview || !manuscript.book || !effectiveTarget) return;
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
        chapters: chapters.map((c) => ({
          kind: c.kind, number_label: c.number_label, title: c.title, confidence: c.confidence, content: c.content
        }))
      });
      if (bookId !== manuscript.book.book_id) {
        await manuscript.switchBook(bookId); // also opens its first chapter
      } else {
        manuscript.chapters = await data.listChapters(bookId);
        await manuscript.open(manuscript.chapters[0].id);
      }
      await manuscript.refreshBooks();
      await goto('/write');
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  const total = $derived(chapters.reduce((n, c) => n + wordCount(c.content), 0));
  const flagged = $derived(chapters.filter((c) => c.needs_review).length);
</script>

<div class="page">
  <h1>Import a manuscript</h1>
  <p class="lead">Choose a Word (.docx) or OpenDocument (.odt) file. Chapters are detected from headings like
    “Chapter 3. The Road”, Introduction, Prologue and Epilogue. Review the result below before anything is added.</p>

  <button class="primary" onclick={pick} disabled={busy}>{preview ? 'Choose a different file…' : 'Choose file…'}</button>
  {#if error}<p class="err" role="alert">{error}</p>{/if}

  {#if preview}
    <section aria-label="Import review">
      <p><strong>{preview.source_name}</strong> · {chapters.length} chapters · {total.toLocaleString()} words
        {#if flagged}· <span class="warn">{flagged} to check</span>{/if}</p>
      {#if preview.tracked_changes_found}
        <p class="notice" role="note">This file contained tracked changes. All of them were accepted into the text.</p>
      {/if}
      <p class="notice" role="note">Footnotes, images and comments aren’t imported yet; simple tables come in as plain paragraphs.</p>

      <ol class="chapters">
        {#each chapters as c, i (i)}
          <li class:flag={c.needs_review}>
            <div class="row">
              <select bind:value={c.kind} aria-label="Kind">
                {#each KINDS as k}<option value={k}>{k.replace('_', ' ')}</option>{/each}
              </select>
              {#if c.kind === 'chapter'}
                <input class="num" placeholder="No." aria-label="Chapter number"
                       value={c.number_label ?? ''} oninput={(e) => (c.number_label = e.currentTarget.value || null)} />
              {/if}
              <input class="title" placeholder="Title" aria-label="Title" bind:value={c.title} />
              <span class="words">{wordCount(c.content).toLocaleString()} w</span>
              <span class="badge" class:low={c.needs_review} title="Detection confidence">
                {c.needs_review ? 'Check' : 'OK'} · {Math.round(c.confidence * 100)}%
              </span>
            </div>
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
                    <span class="txt">{b.type === 'sceneBreak' ? '* * *' : textOf(b).slice(0, 140) || '(empty)'}</span>
                    {#if bi > 0}<button onclick={() => split(i, bi)}>Start new chapter here</button>{/if}
                  </li>
                {/each}
              </ol>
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
        <button class="primary" onclick={commit} disabled={busy || chapters.length === 0 || !effectiveTarget}>
          Add {chapters.length} chapters to “{targetBook?.title ?? manuscript.book?.title}”</button>
        <p class="hint">They’re added after that book’s existing chapters. You can edit everything afterwards.</p>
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
  .warn { color: #b26a00; font-weight: 600; }
  .chapters, .blocks { list-style: none; padding: 0; margin: 1rem 0; }
  .chapters > li { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 2); padding: calc(0.6rem * var(--density)); margin-bottom: 0.6rem; background: var(--surface); }
  .chapters > li.flag { border-color: #d89a2b; }
  .row { display: flex; gap: 0.5rem; align-items: center; flex-wrap: wrap; }
  .tools { margin-top: 0.4rem; }
  .title { flex: 1; min-width: 10rem; } .num { width: 4rem; }
  input, select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.4rem; }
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
