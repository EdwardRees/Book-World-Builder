<script lang="ts">
  /**
   * Toolbar disclosure for the selected paragraph's layout (indents, spacing, line height, alignment).
   * Shows the effective values (own attr, else the book default for a top-level paragraph, else the app look:
   * the book default never applies to headings or to paragraphs in lists, quotes and the like); a field the selected
   * blocks disagree on shows blank, "mixed". Editing a field patches only that field on every selected block;
   * an emptied field goes back to the default. "Reset to book default" clears every field. Pure apart from the editor commands it issues.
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
    { key: 'indentFirst', label: 'First-line indent', min: -360, max: 720, step: 0.5, unit: 'pt', fallback: 0 },
    { key: 'indentLeft', label: 'Left indent', min: 0, max: 720, step: 0.5, unit: 'pt', fallback: 0 },
    { key: 'indentRight', label: 'Right indent', min: 0, max: 720, step: 0.5, unit: 'pt', fallback: 0 },
    { key: 'spaceBefore', label: 'Space before', min: 0, max: 720, step: 0.5, unit: 'pt', fallback: 0 },
    { key: 'spaceAfter', label: 'Space after', min: 0, max: 720, step: 0.5, unit: 'pt', fallback: null, hint: 'default' },
    { key: 'lineHeight', label: 'Line height', min: 0.5, max: 10, step: 0.05, unit: '×', fallback: null, hint: 'inherit' }
  ];

  const uid = Math.random().toString(36).slice(2, 8);
  let open = $state(false);
  let wrap = $state<HTMLDivElement>();
  let button = $state<HTMLButtonElement>();

  /**
   * Every paragraph or heading in the selection, with its own explicit attrs (null ones are absent) and
   * whether the book default applies to it (a paragraph directly in the document).
   */
  const blocks = $derived.by<{ own: ParaFormat; bookDefault: boolean }[]>(() => {
    void tick;
    if (!editor || editor.isDestroyed) return [];
    const { from, to } = editor.state.selection;
    const out: { own: ParaFormat; bookDefault: boolean }[] = [];
    editor.state.doc.nodesBetween(from, to, (node, _pos, parent) => {
      if (node.type.name !== 'paragraph' && node.type.name !== 'heading') return;
      const a = node.attrs as Record<string, unknown>;
      const own: Record<string, unknown> = {};
      for (const k of FORMAT_KEYS) if (a[k] != null) own[k] = a[k];
      out.push({ own: own as ParaFormat, bookDefault: node.type.name === 'paragraph' && parent?.type.name === 'doc' });
      return false;
    });
    return out;
  });
  const hasBlock = $derived(blocks.length > 0);

  /** A field's effective value per block (own, else book default where it applies); mixed when the blocks disagree, else the shared value. */
  function shown<K extends keyof ParaFormat>(k: K): { mixed: boolean; value: ParaFormat[K] | undefined } {
    const vals = blocks.map((b) => b.own[k] ?? (b.bookDefault ? defaults?.[k] : undefined));
    return { mixed: vals.some((v) => v !== vals[0]), value: vals[0] };
  }
  const alignShown = $derived(shown('align'));

  function patch(p: Parameters<Editor['commands']['updateParagraphFormat']>[0]) {
    // no .focus(): focus stays in the field so the popover stays open and a keyboard user can keep editing
    editor?.chain().updateParagraphFormat(p).run();
  }

  function commit(f: (typeof FIELDS)[number], el: HTMLInputElement) {
    if (!hasBlock) return;
    const raw = el.value.trim();
    // empty (including what a browser reports for junk such as "1e999") clears the field
    const n = raw === '' ? NaN : Number(raw);
    if (!Number.isFinite(n)) { patch({ [f.key]: null }); return; }
    const v = Math.min(f.max, Math.max(f.min, n));
    el.value = String(v); // show the clamped value even if the state is unchanged
    patch({ [f.key]: v });
  }

  function commitAlign(value: string) {
    if (value) patch({ align: value });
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
  <button type="button" bind:this={button} class:on={open} aria-expanded={open} aria-controls={open ? `pf-${uid}` : undefined} onclick={() => (open = !open)}>Paragraph</button>
  {#if open}
    <div class="panel" id={`pf-${uid}`} role="group" aria-label="Paragraph format">
      {#each FIELDS as f (f.key)}
        {@const s = shown(f.key)}
        <label>{f.label}{f.unit === 'pt' ? ' (pt)' : ''}
          <input type="number" min={f.min} max={f.max} step={f.step} disabled={!hasBlock}
                 value={s.mixed ? '' : (s.value ?? f.fallback ?? '')} placeholder={s.mixed ? 'mixed' : (f.hint ?? '')}
                 onchange={(e) => commit(f, e.currentTarget)} />
        </label>
      {/each}
      <label>Alignment
        <select disabled={!hasBlock} value={alignShown.mixed ? '' : (alignShown.value ?? 'left')} onchange={(e) => commitAlign(e.currentTarget.value)}>
          {#if alignShown.mixed}<option value="" disabled>Mixed</option>{/if}
          <option value="left">Left</option>
          <option value="center">Centre</option>
          <option value="right">Right</option>
          <option value="justify">Justified</option>
        </select>
      </label>
      <button type="button" class="reset" disabled={!hasBlock} onclick={() => editor?.chain().setParagraphFormat({}).run()}>Reset to book default</button>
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
