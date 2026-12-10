<script lang="ts">
  /**
   * Toolbar disclosure for the selected paragraph's layout (indents, spacing, line height, alignment).
   * Shows the effective values (own attr, else the book default, else the app look). Editing one field
   * sends that field merged onto the paragraph's own explicit attrs; an emptied field goes back to the
   * default. "Reset to book default" clears every field. Pure apart from the editor commands it issues.
   */
  import type { Editor } from '@tiptap/core';
  import type { ParaFormat } from '$lib/types';
  import { FORMAT_KEYS } from '$lib/editor/extensions/paragraphFormat';

  let { editor, tick = 0, defaults = null }: {
    editor: Editor | undefined;
    /** Bumped by the host on every editor transaction so the shown values follow the selection. */
    tick?: number;
    /** The book's paragraph default, if any. */
    defaults?: ParaFormat | null;
  } = $props();

  type NumKey = Exclude<keyof ParaFormat, 'align'>;
  const FIELDS: { key: NumKey; label: string; min: number; max: number; step: number; unit: string; fallback: number | null; hint?: string }[] = [
    { key: 'indentFirst', label: 'First-line indent', min: -360, max: 720, step: 1, unit: 'pt', fallback: 0 },
    { key: 'indentLeft', label: 'Left indent', min: 0, max: 720, step: 1, unit: 'pt', fallback: 0 },
    { key: 'indentRight', label: 'Right indent', min: 0, max: 720, step: 1, unit: 'pt', fallback: 0 },
    { key: 'spaceBefore', label: 'Space before', min: 0, max: 720, step: 1, unit: 'pt', fallback: 0 },
    { key: 'spaceAfter', label: 'Space after', min: 0, max: 720, step: 1, unit: 'pt', fallback: null, hint: 'default' },
    { key: 'lineHeight', label: 'Line height', min: 0.5, max: 10, step: 0.05, unit: '×', fallback: null, hint: 'inherit' }
  ];

  const uid = Math.random().toString(36).slice(2, 8);
  let open = $state(false);
  let wrap = $state<HTMLDivElement>();
  let button = $state<HTMLButtonElement>();

  const num = (v: unknown): number | undefined => (typeof v === 'number' && Number.isFinite(v) ? v : undefined);

  /** The first paragraph or heading in the selection: its own explicit attrs (null ones are absent). */
  const own = $derived.by<ParaFormat | null>(() => {
    void tick;
    if (!editor || editor.isDestroyed) return null;
    const { from, to } = editor.state.selection;
    let found: Record<string, unknown> | null = null;
    editor.state.doc.nodesBetween(from, to, (node) => {
      if (found) return false;
      if (node.type.name === 'paragraph' || node.type.name === 'heading') { found = node.attrs; return false; }
    });
    if (!found) return null;
    const a: Record<string, unknown> = found;
    const out: Record<string, unknown> = {};
    for (const k of FORMAT_KEYS) if (a[k] != null) out[k] = a[k];
    return out as ParaFormat;
  });

  const effective = (k: NumKey): number | undefined => num(own?.[k]) ?? num(defaults?.[k]);
  const effectiveAlign = $derived(own?.align ?? defaults?.align ?? 'left');

  function apply(fmt: ParaFormat) {
    editor?.chain().focus().setParagraphFormat(fmt).run();
  }

  function commit(f: (typeof FIELDS)[number], el: HTMLInputElement) {
    if (!own) return;
    const next: ParaFormat = { ...own };
    const raw = el.value.trim();
    if (raw === '') delete next[f.key];
    else {
      const n = Number(raw);
      if (!Number.isFinite(n)) { el.value = String(effective(f.key) ?? f.fallback ?? ''); return; }
      const v = Math.min(f.max, Math.max(f.min, n));
      next[f.key] = v;
      el.value = String(v); // show the clamped value even if the state is unchanged
    }
    apply(next);
  }

  function commitAlign(value: string) {
    if (!own) return;
    apply({ ...own, align: value as NonNullable<ParaFormat['align']> });
  }

  function close(restore: boolean) {
    open = false;
    if (restore) button?.focus();
  }
  function onkeydown(e: KeyboardEvent) {
    if (open && e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(true); }
  }
  /** Tabbing out of the popover closes it (no trap, nothing left floating). */
  function onfocusout(e: FocusEvent) {
    const to = e.relatedTarget as Node | null;
    if (open && to && wrap && !wrap.contains(to)) open = false;
  }
</script>

<div class="pf" bind:this={wrap} {onkeydown} onfocusout={onfocusout} role="presentation">
  <button type="button" bind:this={button} class:on={open} aria-expanded={open} aria-controls={`pf-${uid}`} onclick={() => (open = !open)}>Paragraph</button>
  {#if open}
    <div class="panel" id={`pf-${uid}`} role="group" aria-label="Paragraph format">
      {#each FIELDS as f (f.key)}
        <label>{f.label}{f.unit === 'pt' ? ' (pt)' : ''}
          <input type="number" min={f.min} max={f.max} step={f.step} disabled={!own}
                 value={effective(f.key) ?? f.fallback ?? ''} placeholder={f.hint ?? ''}
                 onchange={(e) => commit(f, e.currentTarget)} />
        </label>
      {/each}
      <label>Alignment
        <select disabled={!own} value={effectiveAlign} onchange={(e) => commitAlign(e.currentTarget.value)}>
          <option value="left">Left</option>
          <option value="center">Centre</option>
          <option value="right">Right</option>
          <option value="justify">Justified</option>
        </select>
      </label>
      <button type="button" class="reset" disabled={!own} onclick={() => apply({})}>Reset to book default</button>
    </div>
  {/if}
</div>

<style>
  .pf { position: relative; display: inline-block; }
  .pf > button { min-width: 2rem; height: 2rem; padding: 0 0.5rem; border: 1px solid transparent; border-radius: var(--radius); background: none; color: var(--fg); cursor: pointer; }
  .pf > button:hover { background: var(--hover); }
  .pf > button.on { background: var(--accent-soft); border-color: var(--accent); }
  .panel { position: absolute; z-index: 20; top: 100%; left: 0; margin-top: 0.25rem; display: grid; grid-template-columns: 1fr 1fr; gap: 0.5rem 0.75rem; padding: 0.75rem; width: 20rem; background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); box-shadow: 0 4px 16px rgb(0 0 0 / 0.18); font-size: 0.8rem; }
  .panel label { display: flex; flex-direction: column; gap: 0.15rem; }
  .panel input, .panel select { background: var(--bg); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.25rem 0.4rem; min-width: 0; }
  .reset { grid-column: 1 / -1; background: var(--bg); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.6rem; cursor: pointer; }
  .reset:disabled { opacity: 0.5; cursor: default; }
</style>
