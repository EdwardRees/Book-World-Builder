<script lang="ts">
  /**
   * Add or edit a fact (a secret, lie or rumour). Props in, callbacks out. Everything is a form field: Save submits,
   * Esc or Cancel closes. A blank chapter means "from the start".
   */
  import { chapterOptions } from '$lib/knowledge';
  import { KNOWLEDGE_LIMITS, type EntrySummary, type Fact, type FactEdit, type WorldChapter } from '$lib/types';

  let {
    chapters,
    entries,
    initial = null,
    onsave,
    oncancel
  }: {
    /** In story order. */
    chapters: WorldChapter[];
    entries: EntrySummary[];
    initial?: Fact | null;
    onsave: (edit: FactEdit) => Promise<void>;
    oncancel: () => void;
  } = $props();

  const uid = $props.id();
  const options = $derived(chapterOptions(chapters));
  // svelte-ignore state_referenced_locally
  let text = $state(initial?.text ?? '');
  // svelte-ignore state_referenced_locally
  let about = $state(initial?.about_entry_id ?? '');
  // svelte-ignore state_referenced_locally
  let isTrue = $state(initial?.is_true ?? true);
  // svelte-ignore state_referenced_locally
  let from = $state(initial?.from_chapter_id ?? '');
  // svelte-ignore state_referenced_locally
  let reveal = $state(initial?.reveal_chapter_id ?? '');
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function submit(e: Event) {
    e.preventDefault();
    if (busy) return;
    if (!text.trim()) { error = 'Write the fact.'; return; }
    busy = true;
    error = null;
    try {
      await onsave({ text, about_entry_id: about || null, is_true: isTrue, from_chapter_id: from || null, reveal_chapter_id: reveal || null });
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }
  function keydown(e: KeyboardEvent) {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); oncancel(); }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<form onsubmit={submit} onkeydown={keydown} aria-label={initial ? 'Edit fact' : 'Add fact'}>
  <label>Fact
    <textarea id="{uid}-text" rows="3" maxlength={KNOWLEDGE_LIMITS.text} bind:value={text} placeholder="e.g. The queen is still alive"></textarea>
  </label>
  <div class="row">
    <label>About (optional)
      <select id="{uid}-about" bind:value={about}>
        <option value="">Nothing in particular</option>
        {#each entries as en (en.id)}<option value={en.id}>{en.name}</option>{/each}
      </select>
    </label>
    <label class="check"><input type="checkbox" bind:checked={isTrue} /> True (untick for a lie or rumour)</label>
  </div>
  <div class="row">
    <label>Comes to exist at
      <select id="{uid}-from" bind:value={from}>
        <option value="">From the start</option>
        {#each options as o (o.id)}<option value={o.id}>{o.label}</option>{/each}
      </select>
    </label>
    <label>Reader learns it at
      <select id="{uid}-reveal" bind:value={reveal}>
        <option value="">From the start</option>
        {#each options as o (o.id)}<option value={o.id}>{o.label}</option>{/each}
      </select>
    </label>
  </div>
  {#if error}<p class="problem" role="alert">{error}</p>{/if}
  <div class="row">
    <button type="submit" disabled={busy}>Save fact</button>
    <button type="button" onclick={oncancel}>Cancel</button>
  </div>
</form>

<style>
  form { display: flex; flex-direction: column; gap: 0.5rem; max-width: 40rem; }
  .row { display: flex; gap: 0.75rem; flex-wrap: wrap; align-items: end; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  label.check { flex-direction: row; align-items: center; gap: 0.4rem; font-size: 0.9rem; color: var(--fg); }
  input, textarea, select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; font-family: inherit; }
  textarea { resize: vertical; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); }
  button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.5; cursor: not-allowed; }
  .problem { margin: 0; font-size: 0.85rem; color: var(--danger, #b3261e); }
</style>
