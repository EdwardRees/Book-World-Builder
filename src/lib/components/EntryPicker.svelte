<script lang="ts">
  import { filterEntriesByName } from '$lib/world';
  import type { EntrySummary } from '$lib/types';

  let {
    label,
    entries,
    value,
    onchange,
    placeholder = 'None'
  }: {
    label: string;
    entries: EntrySummary[];
    value: string | null;
    onchange: (id: string | null) => void;
    placeholder?: string;
  } = $props();

  const uid = $props.id();
  let open = $state(false);
  let query = $state('');
  let active = $state(0);
  let input: HTMLInputElement | undefined = $state();

  const selected = $derived(entries.find((e) => e.id === value) ?? null);
  const options = $derived(filterEntriesByName(entries, query));
  // Index 0 is the "None" row so the value can be cleared from the keyboard.
  const rows = $derived<(EntrySummary | null)[]>([null, ...options]);

  function show() {
    if (!open) { open = true; query = ''; active = Math.max(0, rows.findIndex((r) => r?.id === value)); }
  }
  function choose(e: EntrySummary | null) {
    onchange(e?.id ?? null);
    open = false;
    query = '';
  }
  function key(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') { e.preventDefault(); show(); active = Math.min(rows.length - 1, active + 1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); show(); active = Math.max(0, active - 1); }
    else if (e.key === 'Enter' && open) { e.preventDefault(); choose(rows[active] ?? null); }
    else if (e.key === 'Escape' && open) { e.preventDefault(); e.stopPropagation(); open = false; query = ''; }
  }
</script>

<div class="picker">
  <label for="{uid}-in">{label}</label>
  <input id="{uid}-in" bind:this={input} type="text" role="combobox" autocomplete="off"
         aria-expanded={open} aria-controls="{uid}-list" aria-autocomplete="list"
         aria-activedescendant={open ? `${uid}-o${active}` : undefined}
         placeholder={selected ? '' : placeholder}
         value={open ? query : (selected?.name ?? '')}
         oninput={(e) => { query = e.currentTarget.value; open = true; active = query.trim() ? 1 : 0; }}
         onfocus={show} onclick={show} onkeydown={key}
         onblur={() => { open = false; query = ''; }} />
  {#if open}
    <!-- mousedown (not click) so the input keeps focus and blur doesn't close the list first -->
    <ul id="{uid}-list" role="listbox" aria-label={label}>
      {#each rows as r, i (r?.id ?? '__none')}
        <li id="{uid}-o{i}" role="option" aria-selected={(r?.id ?? null) === value} class:active={i === active}
            onmousedown={(e) => { e.preventDefault(); choose(r); }}>{r ? r.name : 'None'}</li>
      {/each}
      {#if options.length === 0}<li class="none" role="presentation">No matches</li>{/if}
    </ul>
  {/if}
</div>

<style>
  .picker { position: relative; display: flex; flex-direction: column; gap: 0.2rem; }
  label { font-size: 0.8rem; color: var(--muted); }
  input { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.4rem; min-width: 11rem; }
  ul { position: absolute; top: 100%; left: 0; right: 0; z-index: 5; margin: 2px 0 0; padding: 0.2rem; list-style: none; max-height: 12rem; overflow: auto; background: var(--bg); border: 1px solid var(--divider); border-radius: var(--radius); box-shadow: 0 4px 12px rgb(0 0 0 / 0.15); }
  li { padding: 0.25rem 0.4rem; border-radius: 3px; cursor: pointer; }
  li.active { background: var(--accent-soft); outline: 1px solid var(--accent); }
  li[aria-selected='true'] { font-weight: 600; }
  .none { color: var(--muted); cursor: default; }
</style>
