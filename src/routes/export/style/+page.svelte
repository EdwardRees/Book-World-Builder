<script lang="ts">
  import { untrack } from 'svelte';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import BookStylePreview from '$lib/components/BookStylePreview.svelte';
  import { FONTS, LIMITS, MATTER, TRIM_PRESETS, trimSize, validateLayout } from '$lib/bookLayout';
  import type { BookLayoutSettings, BookLayoutState } from '$lib/types';

  let form = $state<BookLayoutSettings | null>(null);
  let saved = $state<BookLayoutSettings | null>(null);
  let isSaved = $state(false);
  let loadedFor = '';
  let error = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let busy = $state(false);
  let confirmReset = $state(false);

  const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v));
  const errors = $derived(form ? validateLayout(form) : {});
  const valid = $derived(Object.keys(errors).length === 0);
  const dirty = $derived(form !== null && saved !== null && JSON.stringify(form) !== JSON.stringify(saved));
  // An invalid form never reaches the preview: it keeps showing the last good settings.
  const previewSettings = $derived(form && valid ? form : saved);
  const custom = $derived(form?.trim.preset === 'custom');
  const shownSize = $derived(form ? trimSize(form) : { w: 0, h: 0 });

  function apply(st: BookLayoutState) {
    form = clone(st.settings);
    saved = clone(st.settings);
    isSaved = st.saved;
  }

  async function load(id: string) {
    error = null;
    notice = null;
    try {
      apply(await data.getBookLayout(id));
    } catch (e) {
      error = String(e);
    }
  }
  $effect(() => {
    const id = manuscript.book?.book_id;
    if (id && id !== loadedFor) {
      loadedFor = id;
      untrack(() => void load(id));
    }
  });

  function onPreset(e: Event) {
    if (!form) return;
    const id = (e.currentTarget as HTMLSelectElement).value;
    form.trim.preset = id;
    const p = TRIM_PRESETS.find((t) => t.id === id);
    if (p) { form.trim.width_mm = p.w; form.trim.height_mm = p.h; }
  }

  async function save() {
    const book = manuscript.book;
    if (!book || !form || !valid) return;
    busy = true;
    error = null;
    notice = null;
    try {
      apply(await data.updateBookLayout(book.book_id, clone(form)));
      notice = 'Book style saved.';
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function reset() {
    const book = manuscript.book;
    if (!book) return;
    busy = true;
    error = null;
    notice = null;
    confirmReset = false;
    try {
      apply(await data.resetBookLayout(book.book_id));
      notice = 'Reset to the built-in defaults. Your book\'s paragraph formatting was kept.';
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  const describe = (...keys: string[]) => keys.filter((k) => errors[k]).map((k) => `err-${k.replace(/\./g, '-')}`).join(' ') || undefined;
  const marginFields = [['inner_mm', 'Inner (spine side)'], ['outer_mm', 'Outer'], ['top_mm', 'Top'], ['bottom_mm', 'Bottom']] as const;
  const count = (t: string) => [...t].length;
</script>

{#snippet fieldError(key: string)}
  {#if errors[key]}<p class="field-err" id={`err-${key.replace(/\./g, '-')}`} data-error={key}>{errors[key]}</p>{/if}
{/snippet}

<main>
  <h1>Book style</h1>
  <p class="lead"><a href="/export">← Back to export</a></p>
  {#if manuscript.book}
    <p class="lead">How <strong>{manuscript.book.title}</strong> looks as a finished book. The Word export uses these settings
      when you choose the “Book style” layout on the Export page. EPUB and print formats will use them too.
      {#if !isSaved}<span class="muted">Nothing saved yet, so the built-in defaults apply.</span>{/if}</p>
  {/if}

  <div aria-live="polite">
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    {#if notice}<p class="ok" role="status">{notice}</p>{/if}
  </div>

  {#if form && previewSettings}
    <div class="layout">
      <form onsubmit={(e) => { e.preventDefault(); void save(); }} aria-label="Book style settings">
        <fieldset>
          <legend>Page size</legend>
          <label>Trim size
            <select value={form.trim.preset} onchange={onPreset} aria-describedby={describe('trim.preset')}>
              {#each TRIM_PRESETS as t (t.id)}<option value={t.id}>{t.label}</option>{/each}
              <option value="custom">Custom size…</option>
            </select>
          </label>
          {@render fieldError('trim.preset')}
          {#if custom}
            <div class="row">
              <label>Width (mm)
                <input type="number" step="0.1" min={LIMITS.trimW[0]} max={LIMITS.trimW[1]} bind:value={form.trim.width_mm}
                  aria-invalid={errors['trim.width_mm'] ? 'true' : undefined} aria-describedby={describe('trim.width_mm')} />
              </label>
              <label>Height (mm)
                <input type="number" step="0.1" min={LIMITS.trimH[0]} max={LIMITS.trimH[1]} bind:value={form.trim.height_mm}
                  aria-invalid={errors['trim.height_mm'] ? 'true' : undefined} aria-describedby={describe('trim.height_mm')} />
              </label>
            </div>
            {@render fieldError('trim.width_mm')}
            {@render fieldError('trim.height_mm')}
          {:else}
            <p class="muted">{shownSize.w} × {shownSize.h} mm</p>
          {/if}
        </fieldset>

        <fieldset>
          <legend>Margins (mm)</legend>
          <div class="row">
            {#each marginFields as [k, label] (k)}
              <label>{label}
                <input type="number" step="0.5" min={LIMITS.margin[0]} max={LIMITS.margin[1]} bind:value={form.margins[k]}
                  aria-invalid={errors[`margins.${k}`] ? 'true' : undefined} aria-describedby={describe(`margins.${k}`)} />
              </label>
            {/each}
          </div>
          {#each ['inner_mm', 'outer_mm', 'top_mm', 'bottom_mm'] as k}{@render fieldError(`margins.${k}`)}{/each}
          {@render fieldError('margins')}
        </fieldset>

        <fieldset>
          <legend>Body text</legend>
          <div class="row">
            <label>Font
              <select bind:value={form.body.font_family} aria-describedby={describe('body.font_family')}>
                {#each FONTS as f (f.name)}<option value={f.name}>{f.name}</option>{/each}
              </select>
            </label>
            <label>Size (pt)
              <input type="number" step="0.5" min={LIMITS.fontPt[0]} max={LIMITS.fontPt[1]} bind:value={form.body.font_size_pt}
                aria-invalid={errors['body.font_size_pt'] ? 'true' : undefined} aria-describedby={describe('body.font_size_pt')} />
            </label>
            <label>Line height
              <input type="number" step="0.05" min={LIMITS.lineHeight[0]} max={LIMITS.lineHeight[1]} bind:value={form.body.line_height}
                aria-invalid={errors['body.line_height'] ? 'true' : undefined} aria-describedby={describe('body.line_height')} />
            </label>
          </div>
          {@render fieldError('body.font_family')}
          {@render fieldError('body.font_size_pt')}
          {@render fieldError('body.line_height')}
          <p class="muted">The font is used as named; Word and e-readers substitute another if it is not installed. “serif” and “sans-serif” let the reader’s device choose.</p>
          <div role="radiogroup" aria-label="Paragraph style">
            <label class="inline"><input type="radio" name="para" value="indent" bind:group={form.body.paragraph_style} /> Indented first line, no space between paragraphs</label>
            <label class="inline"><input type="radio" name="para" value="spaced" bind:group={form.body.paragraph_style} /> Space between paragraphs, no indent</label>
          </div>
          <label>Scene-break symbol
            <input type="text" class="short" bind:value={form.scene_break_glyph} aria-invalid={errors['scene_break_glyph'] ? 'true' : undefined}
              aria-describedby={describe('scene_break_glyph') ?? 'glyph-help'} />
          </label>
          {@render fieldError('scene_break_glyph')}
          <p id="glyph-help" class="muted">Used for “***” scene breaks. A fleuron or image chosen in the editor keeps its own look.</p>
        </fieldset>

        <fieldset>
          <legend>Chapter headings</legend>
          <label>Number style
            <select bind:value={form.chapter.number_format} aria-describedby={describe('chapter.number_format')}>
              <option value="number">Number (Chapter 5)</option>
              <option value="word">Words (Chapter Five)</option>
              <option value="roman">Roman (Chapter V)</option>
              <option value="none">No number (title only)</option>
            </select>
          </label>
          {@render fieldError('chapter.number_format')}
          <label class="inline"><input type="checkbox" bind:checked={form.chapter.show_title} aria-describedby={describe('chapter.show_title')} /> Show the chapter title</label>
          {@render fieldError('chapter.show_title')}
          <label class="inline"><input type="checkbox" bind:checked={form.chapter.new_page} /> Start each chapter on a new page</label>
          <label>Space above the heading (mm)
            <input type="number" step="1" min={LIMITS.dropMm[0]} max={LIMITS.dropMm[1]} bind:value={form.chapter.drop_mm}
              aria-invalid={errors['chapter.drop_mm'] ? 'true' : undefined} aria-describedby={describe('chapter.drop_mm')} />
          </label>
          {@render fieldError('chapter.drop_mm')}
        </fieldset>

        <fieldset>
          <legend>Front and back matter</legend>
          <p class="muted">Fixed order. Front: title page, copyright, dedication, epigraph. Back: acknowledgements, about the author. Blank pages are skipped.</p>
          <label class="inline"><input type="checkbox" bind:checked={form.matter.title_page} /> Title page (title, subtitle and author from Book details)</label>
          {#each MATTER as mt (mt.key)}
            <div class="matter">
              <label class="inline"><input type="checkbox" bind:checked={form.matter[mt.key].include} /> {mt.label} <span class="muted">({mt.where})</span></label>
              {#if form.matter[mt.key].include}
                <label class="block"><span class="sr-only">{mt.label} text</span>
                  <textarea rows="4" bind:value={form.matter[mt.key].text} aria-label={`${mt.label} text`}
                    aria-invalid={errors[`matter.${mt.key}`] ? 'true' : undefined} aria-describedby={describe(`matter.${mt.key}`)}></textarea>
                </label>
                <p class="muted">{count(form.matter[mt.key].text).toLocaleString()} / {mt.max.toLocaleString()} characters. Leave a blank line between paragraphs.</p>
                {@render fieldError(`matter.${mt.key}`)}
              {/if}
            </div>
          {/each}
        </fieldset>

        <div class="row actions">
          <button class="primary" type="submit" disabled={busy || !valid || !dirty}>{busy ? 'Saving…' : 'Save book style'}</button>
          {#if confirmReset}
            <span role="alertdialog" aria-label="Confirm reset">Reset the page layout to the defaults? Paragraph formatting from imports is kept.
              <button type="button" onclick={reset} disabled={busy}>Yes, reset</button>
              <button type="button" onclick={() => (confirmReset = false)}>Cancel</button></span>
          {:else}
            <button type="button" onclick={() => (confirmReset = true)} disabled={busy || (!isSaved && !dirty)}>Reset to defaults</button>
          {/if}
          <span class="muted" role="status">{#if !valid}Fix the highlighted fields to save.{:else if dirty}Unsaved changes.{:else if isSaved}Saved.{/if}</span>
        </div>
      </form>

      <aside aria-label="Preview">
        <h2>Preview</h2>
        <BookStylePreview settings={previewSettings} />
        {#if !valid}<p class="muted">The preview shows the last valid settings.</p>{/if}
        <p class="muted">An approximation. Line and page breaks differ in Word, e-readers and print.</p>
      </aside>
    </div>
  {:else if !error}
    <p class="muted">Loading…</p>
  {/if}
</main>

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem 3rem; }
  h1 { margin: 0 0 0.5rem; font-size: 1.4rem; }
  h2 { font-size: 1rem; margin: 0 0 0.5rem; }
  .lead, p { margin: 0.3rem 0; }
  .muted { color: var(--muted); font-size: 0.85rem; }
  .layout { display: flex; gap: 2rem; align-items: flex-start; flex-wrap: wrap; }
  form { flex: 1 1 28rem; max-width: 38rem; min-width: 0; }
  aside { flex: 0 0 auto; position: sticky; top: 0.5rem; }
  fieldset { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); margin: 0 0 1rem; padding: calc(0.6rem * var(--density)) calc(0.9rem * var(--density)) calc(0.8rem * var(--density)); }
  legend { font-weight: 600; padding: 0 0.3rem; }
  label { display: flex; flex-direction: column; gap: 0.15rem; margin: 0.4rem 0; font-size: 0.9rem; }
  label.inline { flex-direction: row; gap: 0.5rem; align-items: baseline; margin: 0.25rem 0; }
  label.block { margin: 0.2rem 0; }
  .row { display: flex; gap: 0.8rem; flex-wrap: wrap; align-items: flex-end; }
  .row label { flex: 1 1 7rem; }
  input, select, textarea { font: inherit; background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.4rem; }
  input[type='checkbox'], input[type='radio'] { padding: 0; }
  input.short { max-width: 8rem; }
  input[aria-invalid='true'], textarea[aria-invalid='true'] { border-color: #b3261e; }
  .field-err { color: #b3261e; font-size: 0.85rem; margin: 0.1rem 0 0.3rem; }
  .matter { margin-top: 0.4rem; }
  .actions { margin: 0.5rem 0 1rem; align-items: center; }
  button { background: var(--surface); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.7rem; cursor: pointer; font: inherit; }
  button:disabled { opacity: 0.55; cursor: not-allowed; }
  button.primary { background: var(--accent); color: var(--bg); border-color: var(--accent); }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); }
  .ok { border-left: 3px solid var(--accent); background: var(--accent-soft); padding: 0.5rem 0.9rem; margin: 0.6rem 0; }
  .sr-only { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
</style>
