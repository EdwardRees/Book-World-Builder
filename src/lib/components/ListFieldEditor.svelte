<script lang="ts">
  /**
   * Editor for a 'list' field: items of short text with an optional note. Everything is a button or input, so it
   * is fully keyboard operable: Add item, and per item Move up, Move down and Remove. Blank rows are kept while
   * editing and dropped on save; nothing is saved while the list has a problem (the message says which).
   */
  import { untrack } from 'svelte';
  import { listProblem, moveItem, toListItems, MAX_LIST_ITEMS, MAX_LIST_NOTE, MAX_LIST_TEXT } from '$lib/templates';
  import type { ListItem } from '$lib/types';

  let {
    label,
    help,
    value,
    onchange
  }: {
    label: string;
    help?: string;
    value: ListItem[];
    /** Called with the cleaned items whenever the list is valid. */
    onchange: (items: ListItem[]) => void;
  } = $props();

  const uid = $props.id();
  interface Row { rid: number; text: string; note: string }
  let seq = 0;
  const rowsOf = (items: ListItem[]): Row[] => items.map((i) => ({ rid: seq++, text: i.text, note: i.note ?? '' }));
  const draftItems = (r: Row[]): ListItem[] => r.map((x) => ({ text: x.text, note: x.note }));

  // svelte-ignore state_referenced_locally
  let rows = $state<Row[]>(rowsOf(value));
  let status = $state('');
  const problem = $derived(listProblem(draftItems(rows)));

  // Follow outside changes (another template, undo, reload), but not our own commits.
  $effect(() => {
    const incoming = JSON.stringify(toListItems(value));
    if (incoming !== untrack(() => JSON.stringify(toListItems(draftItems(rows))))) rows = rowsOf(value);
  });

  function commit() {
    if (listProblem(draftItems(rows))) return;
    onchange(toListItems(draftItems(rows)));
  }
  function add() {
    if (rows.length >= MAX_LIST_ITEMS) return;
    rows = [...rows, { rid: seq++, text: '', note: '' }];
    status = `Item ${rows.length} added.`;
    queueMicrotask(() => document.getElementById(`${uid}-t-${rows[rows.length - 1].rid}`)?.focus());
  }
  function remove(i: number) {
    const rid = rows[i].rid;
    rows = rows.filter((r) => r.rid !== rid);
    status = `Item ${i + 1} removed.`;
    commit();
    const next = rows[Math.min(i, rows.length - 1)];
    queueMicrotask(() => (next ? document.getElementById(`${uid}-t-${next.rid}`) : document.getElementById(`${uid}-add`))?.focus());
  }
  function move(i: number, by: number) {
    rows = moveItem(rows, i, i + by);
    status = `Item moved to position ${i + by + 1} of ${rows.length}.`;
    commit();
  }
</script>

<fieldset class="list">
  <legend>{label}</legend>
  {#if help}<p class="help" id="{uid}-help">{help}</p>{/if}
  {#if rows.length}
    <ol>
      {#each rows as r, i (r.rid)}
        <li>
          <div class="fields">
            <input id="{uid}-t-{r.rid}" bind:value={r.text} maxlength={MAX_LIST_TEXT} placeholder="Item"
                   aria-label="{label}, item {i + 1} of {rows.length}" aria-describedby={help ? `${uid}-help` : undefined}
                   onchange={commit} />
            <input bind:value={r.note} maxlength={MAX_LIST_NOTE} placeholder="Note (optional)"
                   aria-label="{label}, item {i + 1} note" onchange={commit} />
          </div>
          <div class="btns">
            <button type="button" onclick={() => move(i, -1)} disabled={i === 0} aria-label="Move {label} item {i + 1} up">↑</button>
            <button type="button" onclick={() => move(i, 1)} disabled={i === rows.length - 1} aria-label="Move {label} item {i + 1} down">↓</button>
            <button type="button" onclick={() => remove(i)} aria-label="Remove {label} item {i + 1}">Remove</button>
          </div>
        </li>
      {/each}
    </ol>
  {:else}
    <p class="help">Nothing listed yet.</p>
  {/if}
  <div><button type="button" id="{uid}-add" onclick={add} disabled={rows.length >= MAX_LIST_ITEMS}>Add item</button></div>
  {#if problem}<p class="problem" role="alert">{problem} Fix it to save this list.</p>{/if}
  <p class="sr-only" role="status" aria-live="polite">{status}</p>
</fieldset>

<style>
  fieldset.list { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); display: flex; flex-direction: column; gap: calc(0.4rem * var(--density)); margin: 0; }
  legend { font-size: 0.8rem; color: var(--muted); padding: 0 0.3rem; }
  ol { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.4rem; }
  li { display: flex; flex-wrap: wrap; gap: 0.3rem; align-items: flex-start; }
  .fields { flex: 1 1 14rem; display: flex; flex-direction: column; gap: 0.25rem; min-width: 0; }
  .btns { display: flex; gap: 0.25rem; }
  input { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.6rem; color: var(--fg); cursor: pointer; }
  button:disabled { opacity: 0.45; cursor: default; }
  .help { margin: 0; font-size: 0.8rem; color: var(--muted); }
  .problem { margin: 0; font-size: 0.85rem; color: var(--danger, #b3261e); }
  .sr-only { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0; }
</style>
