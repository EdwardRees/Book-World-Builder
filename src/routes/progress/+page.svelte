<script lang="ts">
  import { goto } from '$app/navigation';
  import { manuscript, chapterLabel } from '$lib/stores/manuscript.svelte';
  import { bookStyle } from '$lib/stores/bookStyle.svelte';
  import type { BookUpdate } from '$lib/types';
  import MissingAltWarnings from '$lib/components/MissingAltWarnings.svelte';
  import {
    TRIM_SIZES, estimatePages, percentThrough, positionOf, statusCounts, totalWords, wordsPerPage
  } from '$lib/progress';

  let error = $state<string | null>(null);

  const chapters = $derived(manuscript.chapters);
  const currentId = $derived(manuscript.current?.id ?? null);
  const total = $derived(totalWords(chapters));
  const pct = $derived(percentThrough(chapters, currentId));
  const pos = $derived(positionOf(chapters, currentId));
  const counts = $derived(statusCounts(chapters));
  const trim = $derived(manuscript.book?.trim_size ?? '5x8');
  const wpp = $derived(wordsPerPage(trim, bookStyle.wordsPerPage));
  const pages = $derived(estimatePages(total, wpp.value));
  const trimOptions = $derived(TRIM_SIZES.includes(trim) ? TRIM_SIZES : [...TRIM_SIZES, trim]);
  const SOURCE_NOTE = { override: 'your setting', table: 'typical for this trim size', area: 'scaled from the page area', default: 'a general default' };

  async function saveBook(update: BookUpdate) {
    if (!manuscript.book) return;
    error = null;
    try {
      await manuscript.updateBook(update);
    } catch (e) {
      error = String(e);
    }
  }

  async function saveWpp(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    const raw = el.value.trim();
    error = null;
    try {
      await bookStyle.setWordsPerPage(raw === '' ? null : Number(raw));
    } catch (err) {
      error = String(err);
      el.value = bookStyle.wordsPerPage ? String(bookStyle.wordsPerPage) : '';
    }
  }

  async function open(id: string) {
    await manuscript.open(id);
    await goto('/write');
  }
  const n = (x: number) => x.toLocaleString();
</script>

<main>
  <h1>Where you are</h1>
  {#if manuscript.book}<p class="muted">In <strong>{manuscript.book.title}</strong>{#if manuscript.books.length > 1} (book {manuscript.books.findIndex((b) => b.book_id === manuscript.book?.book_id) + 1} of {manuscript.books.length}){/if}. Switch books from the header or the Home page.</p>{/if}
  {#if error}<div class="err" role="alert">{error}</div>{/if}

  <section aria-labelledby="pos-h">
    <h2 id="pos-h">Position</h2>
    {#if pos && manuscript.current}
      <p>You are in <strong>{chapterLabel(manuscript.current)}</strong> (item {pos.index} of {pos.count}).</p>
    {:else}
      <p class="muted">No chapter is open.</p>
    {/if}
    <div class="bar" role="progressbar" aria-label="Percent of the book, by words, through the current chapter"
         aria-valuemin="0" aria-valuemax="100" aria-valuenow={pct}>
      <div class="fill" style:width="{pct}%"></div>
    </div>
    <p>{pct}% of the book by words, through the end of this chapter ({n(total)} words in all).</p>
  </section>

  <section aria-labelledby="pages-h">
    <h2 id="pages-h">Estimated pages</h2>
    <p class="big">About {n(pages)} {pages === 1 ? 'page' : 'pages'} <span class="approx">(approximate)</span></p>
    <div class="row">
      <label>Trim size
        <select value={trim} onchange={(e) => saveBook({ trim_size: e.currentTarget.value })}>
          {#each trimOptions as t}<option value={t}>{t.replace('x', ' × ')} in</option>{/each}
        </select>
      </label>
      <label>Words per page (override)
        <input type="number" min="50" max="2000" step="1" value={bookStyle.wordsPerPage ?? ''}
               placeholder={String(wordsPerPage(trim).value)} onchange={saveWpp} />
      </label>
    </div>
    <p class="muted">
      Using {n(wpp.value)} words per page ({SOURCE_NOTE[wpp.source]}). This is a rough guess from word count only;
      fonts, margins, chapter openers and dialogue change the real page count.
    </p>
  </section>

  <section aria-labelledby="status-h">
    <h2 id="status-h">Status</h2>
    <p>{counts.draft} draft · {counts.revising} revising · {counts.final} final</p>
  </section>

  <section aria-labelledby="ch-h">
    <h2 id="ch-h">Chapters</h2>
    {#if chapters.length === 0}
      <p class="muted">No chapters yet.</p>
    {:else}
      <table>
        <thead><tr><th scope="col">Chapter</th><th scope="col" class="num">Words</th><th scope="col">Status</th></tr></thead>
        <tbody>
          {#each chapters as c (c.id)}
            <tr class:current={c.id === currentId}>
              <th scope="row"><button type="button" onclick={() => open(c.id)} aria-current={c.id === currentId ? 'true' : undefined}>{chapterLabel(c)}</button></th>
              <td class="num">{n(c.word_count)}</td>
              <td>{c.status}</td>
            </tr>
          {/each}
        </tbody>
        <tfoot><tr><th scope="row">Total</th><td class="num">{n(total)}</td><td></td></tr></tfoot>
      </table>
    {/if}
  </section>

  <section aria-labelledby="book-h">
    <h2 id="book-h">Book details</h2>
    {#if manuscript.book}
      <div class="row">
        <label>Title <input value={manuscript.book.title} onchange={(e) => saveBook({ title: e.currentTarget.value })} /></label>
        <label>Subtitle <input value={manuscript.book.subtitle ?? ''} onchange={(e) => saveBook({ subtitle: e.currentTarget.value.trim() || null })} /></label>
        <label>Author <input value={manuscript.book.author ?? ''} onchange={(e) => saveBook({ author: e.currentTarget.value.trim() || null })} /></label>
      </div>
    {/if}
  </section>

  <section aria-labelledby="alt-h">
    <h2 id="alt-h">Accessibility</h2>
    <MissingAltWarnings heading={false} />
    <p class="muted">Images need alt text before export. Anything missing is listed above.</p>
  </section>
</main>

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem 3rem; max-width: 52rem; }
  h1 { margin: 0 0 1rem; font-size: 1.4rem; }
  h2 { margin: 1.5rem 0 0.4rem; font-size: 1rem; }
  p { margin: 0.3rem 0; }
  .muted, .approx { color: var(--muted); font-size: 0.85rem; }
  .big { font-size: 1.3rem; }
  .bar { height: 0.7rem; border: 1px solid var(--border); border-radius: 999px; background: var(--surface); overflow: hidden; margin: 0.5rem 0; }
  .fill { height: 100%; background: var(--accent); }
  .row { display: flex; gap: 1rem; flex-wrap: wrap; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  input, select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; }
  table { border-collapse: collapse; width: 100%; font-size: 0.9rem; }
  th, td { text-align: left; padding: 0.3rem 0.5rem; border-bottom: 1px solid var(--divider); font-weight: normal; }
  thead th, tfoot th { font-weight: 600; }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  tr.current { background: var(--accent-soft); }
  th button { background: none; border: 0; padding: 0; color: var(--accent); text-decoration: underline; cursor: pointer; font: inherit; text-align: left; }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); }
</style>
