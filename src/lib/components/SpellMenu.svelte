<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { data } from '$lib/data';
  import type { SpellMenuInfo } from '$lib/editor/extensions/spellcheck';

  let {
    info, bookId, onreplace, onaddglossary, onignore, onclose
  }: {
    info: SpellMenuInfo;
    bookId: string | null;
    onreplace: (suggestion: string) => void;
    /** Rejects with a message to show in the menu. */
    onaddglossary: () => Promise<void>;
    onignore: () => void;
    /** `restoreFocus`: return focus to the editor (true for keyboard dismissal and actions). */
    onclose: (restoreFocus: boolean) => void;
  } = $props();

  let menu: HTMLDivElement;
  let suggestions = $state<string[] | null>(null);
  let error = $state<string | null>(null);
  let pos = $state({ left: 0, top: 0 });

  const items = () => [...menu.querySelectorAll<HTMLButtonElement>('[role="menuitem"]')];

  /** Move focus into the menu (used for ArrowDown from the editor when a click opened it). */
  export function focusMenu() { menu.focus({ preventScroll: true }); (items()[0] ?? menu).focus({ preventScroll: true }); }

  onMount(() => {
    const takeFocus = info.source !== 'click';
    if (takeFocus) menu.focus({ preventScroll: true });
    void (async () => {
      try {
        suggestions = bookId ? await data.spellSuggest(bookId, info.word, 5) : [];
      } catch {
        suggestions = [];
      }
      await tick();
      if (takeFocus) items()[0]?.focus();
    })();
    // keep the menu inside the window
    const r = menu.getBoundingClientRect();
    pos = {
      left: Math.max(4, Math.min(info.x, window.innerWidth - r.width - 8)),
      top: Math.max(4, Math.min(info.y + 4, window.innerHeight - r.height - 8))
    };
    const outside = (e: PointerEvent) => { if (!menu.contains(e.target as Node)) onclose(false); };
    document.addEventListener('pointerdown', outside, true);
    return () => document.removeEventListener('pointerdown', outside, true);
  });

  function onkeydown(e: KeyboardEvent) {
    const list = items();
    const i = list.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === 'ArrowDown') { list[(i + 1) % list.length]?.focus(); }
    else if (e.key === 'ArrowUp') { list[(i - 1 + list.length) % list.length]?.focus(); }
    else if (e.key === 'Home') { list[0]?.focus(); }
    else if (e.key === 'End') { list[list.length - 1]?.focus(); }
    else if (e.key === 'Escape') { onclose(true); }
    else if (e.key === 'Tab') { onclose(true); }
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  async function add() {
    try { await onaddglossary(); onclose(true); }
    catch (err) { error = String(err); }
  }
</script>

<div bind:this={menu} class="spell-menu" role="menu" tabindex="-1" aria-label="Spelling: {info.word}"
     style="left: {pos.left}px; top: {pos.top}px" {onkeydown}>
  <div class="head" role="presentation">“{info.word}” is not in the dictionary</div>
  {#if suggestions === null}
    <div class="note" role="status">Looking for suggestions…</div>
  {:else if suggestions.length === 0}
    <div class="note" role="status">No suggestions</div>
  {:else}
    {#each suggestions as s (s)}
      <button type="button" role="menuitem" onclick={() => onreplace(s)}>{s}</button>
    {/each}
  {/if}
  <hr />
  <button type="button" role="menuitem" onclick={add}>Add to glossary</button>
  <button type="button" role="menuitem" onclick={onignore}>Ignore for this session</button>
  {#if error}<div class="err" role="alert">{error}</div>{/if}
</div>

<style>
  .spell-menu { position: fixed; z-index: 50; min-width: 13rem; max-width: 20rem; display: flex; flex-direction: column; padding: 0.3rem; background: var(--surface); color: var(--fg); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); box-shadow: 0 6px 20px rgb(0 0 0 / 0.25); font-size: 0.9rem; }
  .spell-menu:focus { outline: none; }
  .head { padding: 0.25rem 0.5rem; font-size: 0.75rem; color: var(--muted); }
  .note { padding: 0.3rem 0.5rem; color: var(--muted); }
  hr { border: 0; border-top: 1px solid var(--divider); margin: 0.25rem 0; width: 100%; }
  button { text-align: left; background: none; border: 1px solid transparent; border-radius: var(--radius); padding: 0.35rem 0.5rem; cursor: pointer; }
  button:hover, button:focus-visible { background: var(--hover); border-color: var(--accent); outline: none; }
  .err { color: #b3261e; padding: 0.3rem 0.5rem; font-size: 0.8rem; }
</style>
