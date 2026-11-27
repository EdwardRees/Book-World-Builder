<script lang="ts">
  /**
   * An in-app confirmation (never window.confirm): focuses Cancel, traps Tab inside, Esc cancels,
   * and returns focus to the control that opened it. Pure.
   */
  import { onMount } from 'svelte';
  let { title, message, confirmLabel, cancelLabel = 'Cancel', danger = false, onconfirm, oncancel }: {
    title: string; message: string; confirmLabel: string; cancelLabel?: string; danger?: boolean;
    onconfirm: () => void; oncancel: () => void;
  } = $props();
  let box: HTMLDivElement | undefined = $state();
  let cancelBtn: HTMLButtonElement | undefined = $state();
  let opener: Element | null = null;
  onMount(() => {
    opener = document.activeElement;
    cancelBtn?.focus();
    return () => { if (opener instanceof HTMLElement && opener.isConnected) opener.focus(); };
  });
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); oncancel(); return; }
    if (e.key !== 'Tab' || !box) return;
    const f = [...box.querySelectorAll<HTMLElement>('button:not([disabled])')];
    if (!f.length) return;
    const first = f[0], last = f[f.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  }
</script>

<div class="scrim">
  <div class="dlg" role="alertdialog" aria-modal="true" aria-labelledby="cd-t" aria-describedby="cd-m" bind:this={box} {onkeydown} tabindex="-1">
    <h3 id="cd-t">{title}</h3>
    <p id="cd-m">{message}</p>
    <div class="btns">
      <button type="button" class="btn" bind:this={cancelBtn} onclick={oncancel}>{cancelLabel}</button>
      <button type="button" class="btn" class:dng={danger} class:pri={!danger} onclick={onconfirm}>{confirmLabel}</button>
    </div>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 50; background: rgb(0 0 0 / 40%); display: grid; place-items: center; padding: 1rem; }
  .dlg { background: var(--surface); color: var(--fg); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 2); padding: 1rem; max-width: 26rem; width: 100%; box-shadow: 0 8px 32px rgb(0 0 0 / 35%); }
  h3 { margin: 0 0 0.5rem; font-size: 1rem; }
  p { margin: 0 0 1rem; }
  .btns { display: flex; justify-content: flex-end; gap: 0.5rem; }
  .btn { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.8rem; cursor: pointer; }
  .pri { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  .dng { border-color: var(--spell); color: var(--spell); }
</style>
