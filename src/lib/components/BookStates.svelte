<script lang="ts">
  /**
   * An entry's "Per book" section: for each book in story order, the entry's role, status and summary there.
   * Props in, callbacks out (the parent talks to the data adapter). Every action is a button or a form field:
   * Add/Edit open a small form (Enter saves from a single-line field, Esc cancels), Clear asks first.
   */
  import { tick } from 'svelte';
  import { BOOK_STATE_LIMITS, type BookState, type BookSummary } from '$lib/types';

  type Draft = { role: string; status: string; summary: string };
  let {
    books,
    states,
    mentionCounts,
    onsave,
    onclear
  }: {
    /** In story order. */
    books: BookSummary[];
    states: BookState[];
    /** Mentions of this entry per book id (missing means none). */
    mentionCounts: Record<string, number>;
    onsave: (bookId: string, draft: Draft) => Promise<void>;
    onclear: (bookId: string) => Promise<void>;
  } = $props();

  const uid = $props.id();
  const ROLES = ['protagonist', 'antagonist', 'supporting', 'cameo', 'mentioned only'];
  const STATUSES = ['alive', 'dead', 'missing', 'unknown'];
  const byBook = $derived(new Map(states.map((s) => [s.book_id, s])));

  let editing = $state<string | null>(null);
  let confirming = $state<string | null>(null);
  let draft = $state<Draft>({ role: '', status: '', summary: '' });
  let error = $state<string | null>(null);
  let busy = $state(false);

  const times = (n: number) => (n === 1 ? 'once' : `${n} times`);

  async function open(bookId: string) {
    const s = byBook.get(bookId);
    draft = { role: s?.role ?? '', status: s?.status ?? '', summary: s?.summary ?? '' };
    error = null;
    confirming = null;
    editing = bookId;
    await tick();
    document.getElementById(`${uid}-role-${bookId}`)?.focus();
  }
  async function closeTo(bookId: string) {
    editing = null;
    confirming = null;
    await tick();
    document.getElementById(`${uid}-act-${bookId}`)?.focus();
  }
  async function save(e: Event, bookId: string) {
    e.preventDefault();
    if (busy) return;
    if (!draft.role.trim() && !draft.status.trim() && !draft.summary.trim()) {
      error = 'Enter a role, a summary or a status, or cancel.';
      return;
    }
    busy = true;
    error = null;
    try {
      await onsave(bookId, { ...draft });
      await closeTo(bookId);
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }
  async function clear(bookId: string) {
    busy = true;
    error = null;
    try {
      await onclear(bookId);
      await closeTo(bookId);
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }
  function keydown(e: KeyboardEvent, bookId: string) {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); void closeTo(bookId); }
  }
</script>

<section aria-labelledby="{uid}-h" class="perbook">
  <h3 id="{uid}-h">Per book</h3>
  <p class="hint">How this entry looks or stands in each book, in your own words: its role, its status, and a summary of where it is at the start of (or during) that book.</p>
  <datalist id="{uid}-roles">{#each ROLES as r (r)}<option value={r}></option>{/each}</datalist>
  <datalist id="{uid}-statuses">{#each STATUSES as r (r)}<option value={r}></option>{/each}</datalist>
  <ol class="books">
    {#each books as b (b.book_id)}
      {@const s = byBook.get(b.book_id)}
      {@const n = mentionCounts[b.book_id] ?? 0}
      <li data-book={b.book_id}>
        <h4>{b.series_order}. {b.title}</h4>
        {#if editing === b.book_id}
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
          <form onsubmit={(e) => save(e, b.book_id)} onkeydown={(e) => keydown(e, b.book_id)} aria-label="State in {b.title}">
            <div class="row">
              <label>Role
                <input id="{uid}-role-{b.book_id}" list="{uid}-roles" maxlength={BOOK_STATE_LIMITS.role} bind:value={draft.role} />
              </label>
              <label>Status
                <input id="{uid}-status-{b.book_id}" list="{uid}-statuses" maxlength={BOOK_STATE_LIMITS.status} bind:value={draft.status} />
              </label>
            </div>
            <label>Summary
              <textarea id="{uid}-summary-{b.book_id}" rows="3" maxlength={BOOK_STATE_LIMITS.summary} bind:value={draft.summary}></textarea>
            </label>
            {#if error}<p class="problem" role="alert">{error}</p>{/if}
            <div class="row">
              <button type="submit" disabled={busy}>Save</button>
              <button type="button" onclick={() => closeTo(b.book_id)}>Cancel</button>
            </div>
          </form>
        {:else if s}
          <dl class="state">
            {#if s.role}<div><dt>Role</dt><dd>{s.role}</dd></div>{/if}
            {#if s.status}<div><dt>Status</dt><dd>{s.status}</dd></div>{/if}
            {#if s.summary}<div><dt>Summary</dt><dd class="summary">{s.summary}</dd></div>{/if}
          </dl>
          {#if n === 0}<p class="hint">Not mentioned in this book yet.</p>{/if}
          {#if confirming === b.book_id}
            <p role="alert">Clear the state recorded for {b.title}?</p>
            <div class="row">
              <button type="button" onclick={() => clear(b.book_id)} disabled={busy}>Clear state</button>
              <button type="button" onclick={() => (confirming = null)}>Keep it</button>
            </div>
            {#if error}<p class="problem" role="alert">{error}</p>{/if}
          {:else}
            <div class="row">
              <button type="button" id="{uid}-act-{b.book_id}" onclick={() => open(b.book_id)} aria-label="Edit state in {b.title}">Edit</button>
              <button type="button" onclick={() => { error = null; confirming = b.book_id; }} aria-label="Clear state in {b.title}">Clear…</button>
            </div>
          {/if}
        {:else}
          <p class="hint">{n > 0 ? `Appears ${times(n)}, no state recorded.` : 'No state recorded.'}</p>
          <button type="button" id="{uid}-act-{b.book_id}" onclick={() => open(b.book_id)} aria-label="Add state in {b.title}">Add state</button>
        {/if}
      </li>
    {/each}
  </ol>
</section>

<style>
  .perbook { display: flex; flex-direction: column; gap: 0.3rem; }
  h3 { margin: 0.5rem 0 0.25rem; font-size: 1rem; }
  h4 { margin: 0 0 0.25rem; font-size: 0.9rem; }
  .hint { color: var(--muted); font-size: 0.85rem; margin: 0.15rem 0 0.4rem; }
  ol.books { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.6rem; }
  li { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); padding: calc(0.5rem * var(--density)) calc(0.75rem * var(--density)); }
  form { display: flex; flex-direction: column; gap: 0.5rem; }
  .row { display: flex; gap: 0.5rem; flex-wrap: wrap; align-items: end; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  input, textarea { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; font-family: inherit; }
  textarea { resize: vertical; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.5; cursor: not-allowed; }
  dl.state { margin: 0 0 0.4rem; display: flex; flex-direction: column; gap: 0.2rem; }
  dl.state div { display: flex; gap: 0.5rem; }
  dt { color: var(--muted); font-size: 0.8rem; min-width: 4rem; }
  dd { margin: 0; }
  .summary { white-space: pre-wrap; }
  .problem { margin: 0; font-size: 0.85rem; color: var(--danger, #b3261e); }
</style>
