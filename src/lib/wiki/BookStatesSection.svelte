<script lang="ts">
  /** "In each book": the entry's role, status and notes per book, in story order. Props in, callbacks out. */
  import type { BookStatesSectionData } from './page';

  let { section }: { section: BookStatesSectionData } = $props();
  const line = (s: { role: string | null; status: string | null }) => [s.role, s.status].filter(Boolean).join(', ');
</script>

<section class="book-states" aria-labelledby="in-each-book">
  <h2 id="in-each-book">In each book</h2>
  <div class="toggles">
    <label><input type="checkbox" checked={section.showNotes} onchange={(e) => section.ontogglenotes(e.currentTarget.checked)} /> Show per-book notes</label>
    {#if section.laterCount > 0 || section.includeLater}
      <label><input type="checkbox" checked={section.includeLater} onchange={(e) => section.ontogglelater(e.currentTarget.checked)} /> Include later books</label>
    {/if}
  </div>
  {#if section.reason}<p class="reason">{section.reason}</p>{/if}
  {#if !section.showNotes}
    <p class="hint" role="status">Per-book notes are hidden{section.hiddenNow > 0 ? ` (${section.hiddenNow} ${section.hiddenNow === 1 ? 'book has' : 'books have'} notes up to the book you are working on)` : ''}.</p>
  {:else if section.items.length === 0}
    <p class="hint" role="status">No notes for the books up to the one you are working on.</p>
  {:else}
    <ol>
      {#each section.items as s (s.id)}
        <li data-book={s.book_id}>
          <strong>{s.series_order}. {s.book_title}</strong>
          {#if line(s)}<span class="state">{line(s)}</span>{/if}
          {#if s.summary}<p class="summary">{s.summary}</p>{/if}
        </li>
      {/each}
    </ol>
  {/if}
  {#if section.laterCount > 0}
    <p class="hint">{section.laterCount} more {section.laterCount === 1 ? 'book has' : 'books have'} notes after the one you are working on; tick "Include later books" to see {section.laterCount === 1 ? 'it' : 'them'}.</p>
  {/if}
</section>

<style>
  .book-states h2 { font-size: 1.15rem; margin: 0 0 0.4rem; }
  .toggles { display: flex; gap: 1.25rem; flex-wrap: wrap; font-size: 0.9rem; }
  label { display: inline-flex; gap: 0.4rem; align-items: center; }
  .reason, .hint { color: var(--muted); font-size: 0.9rem; margin: 0.4rem 0; }
  ol { margin: 0.5rem 0 0; padding: 0; list-style: none; display: grid; gap: 0.6rem; }
  li { border-left: 2px solid var(--divider); padding-left: 0.75rem; }
  .state { margin-left: 0.5rem; color: var(--muted); }
  .summary { margin: 0.2rem 0 0; white-space: pre-wrap; }
</style>
