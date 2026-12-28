<script lang="ts">
  import { onMount, onDestroy, untrack, tick as nextTick } from 'svelte';
  import { Editor } from '@tiptap/core';
  import StarterKit from '@tiptap/starter-kit';
  import { SmallCaps } from '$lib/editor/extensions/smallCaps';
  import { NodeSelection } from '@tiptap/pm/state';
  import { SceneBreak, effectiveChoice } from '$lib/editor/extensions/sceneBreak';
  import { cleanSize, ORNAMENT_MIN, ORNAMENT_MAX } from '$lib/ornament';
  import { Image } from '$lib/editor/extensions/image';
  import { Letter } from '$lib/editor/extensions/letter';
  import { TextThreadBlock } from '$lib/editor/extensions/textThread';
  import { assetUrl, pickAndImport } from '$lib/assets';
  import { bookStyle } from '$lib/stores/bookStyle.svelte';
  import type { SceneBreakStyle } from '$lib/types';
  import { Indent, moveBlock } from '$lib/editor/extensions/indent';
  import { PastePlain } from '$lib/editor/extensions/pastePlain';
  import { ParagraphFormat, stripNullFormat } from '$lib/editor/extensions/paragraphFormat';
  import { ProtectedTypography } from '$lib/editor/extensions/protectedTypography';
  import { BlockHandles } from '$lib/editor/extensions/blockHandles';
  import { Spellcheck, type SpellMenuInfo } from '$lib/editor/extensions/spellcheck';
  import SpellMenu from '$lib/components/SpellMenu.svelte';
  import { FindReplace } from '$lib/editor/extensions/findReplace';
  import FindBar from '$lib/components/FindBar.svelte';
  import { findBar, lockOf, lockStatus } from '$lib/findBarState.svelte';
  import ParagraphFormatControl from '$lib/components/ParagraphFormat.svelte';
  import WikiSuggest from '$lib/components/WikiSuggest.svelte';
  import { WikiLink, refreshWikiLinks, type SuggestUi } from '$lib/editor/extensions/wikilink';
  import type { WikiTarget } from '$lib/wiki/suggest';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { settings } from '$lib/stores/settings.svelte';
  import { dictionary } from '$lib/stores/dictionary.svelte';

  let {
    content,
    onchange,
    tabIndent,
    label = 'Chapter text',
    compact = false,
    spell = true,
    find = false,
    wikiLinks
  }: {
    content: string; onchange: (json: string) => void;
    /** Overrides the app setting (the chapter notes editor passes false). */
    tabIndent?: boolean; label?: string; compact?: boolean;
    /** Dictionary spell-check (also needs the app setting on). */
    spell?: boolean;
    /** Find and replace: the toolbar button, Ctrl/Cmd+F and the bar (the main chapter editor only; elsewhere the browser's own find stays). */
    find?: boolean;
    /** Turns on `[[` wiki links (entry bodies). The `targets` are the names and aliases a link can point at. */
    wikiLinks?: { targets: () => WikiTarget[] };
  } = $props();

  let el: HTMLDivElement;
  let editor: Editor | undefined;
  /** The editor as a stable (non-reactive-per-transaction) value for the Find bar. */
  let barEditor = $state.raw<Editor>();
  let findComp = $state<FindBar>();
  let tick = $state(0);
  let menu = $state<SpellMenuInfo | null>(null);
  let spellMenu = $state<SpellMenu>();
  let spellHint = $state(false);
  let spellHintTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => { if (menu || !settings.spellcheck) spellHint = false; });
  let suggest = $state<SuggestUi | null>(null);
  const listId = `wikilink-${Math.random().toString(36).slice(2, 8)}`;
  let notice = $state<string | null>(null);
  /** Polite live-region text (ornament resize). */
  let announcement = $state('');
  let altInput = $state<HTMLInputElement>();
  /** The image or scene break currently selected as a node, for the options bar. */
  const selected = $derived.by(() => {
    void tick;
    const sel = editor?.state.selection;
    if (!(sel instanceof NodeSelection)) return null;
    const t = sel.node.type.name;
    return t === 'image' || t === 'sceneBreak' ? { type: t, attrs: sel.node.attrs as Record<string, unknown> } : null;
  });
  const inThread = $derived.by(() => { void tick; return editor?.isActive('textThread') ?? false; });
  const liveEditor = () => { void tick; return editor; };
  /** Read-only for a whole-book replace (the Find bar's lock): the editing buttons are disabled too. */
  const locked = $derived.by(() => { void lockStatus.version; return !!lockOf(barEditor); });
  const active = (name: string, attrs?: object) => {
    void tick; // re-evaluate on every transaction
    return editor?.isActive(name, attrs) ?? false;
  };

  function parse(json: string) {
    try {
      const d = JSON.parse(json);
      return d?.type === 'doc' ? d : { type: 'doc', content: [{ type: 'paragraph' }] };
    } catch {
      return { type: 'doc', content: [{ type: 'paragraph' }] };
    }
  }

  onMount(() => {
    editor = new Editor({
      element: el,
      content: parse(content),
      extensions: [
        StarterKit.configure({ heading: { levels: [1, 2, 3] } }),
        ProtectedTypography.configure({ getProtectedTerms: () => dictionary.protectedTerms }),
        SmallCaps,
        ParagraphFormat,
        // always in the schema (a body must never lose its links when loaded); the `[[` behaviour needs `wikiLinks`
        WikiLink.configure({ enabled: () => !!wikiLinks, getTargets: () => wikiLinks?.targets() ?? [], onSuggest: (ui) => (suggest = ui), listId }),
        SceneBreak.configure({ getDefault: () => bookStyle.sceneBreak, resolveSrc: assetUrl, announce: (n) => { announcement = ''; setTimeout(() => { announcement = `Ornament size ${n} percent of text width`; }, 50); } }),
        Image.configure({ resolveSrc: assetUrl, resolveAlt: assetAlt }),
        Letter,
        ...TextThreadBlock,
        PastePlain,
        Indent.configure({ enabled: () => tabIndent ?? settings.tabIndent }),
        ...(compact ? [] : [BlockHandles]),
        ...(find ? [FindReplace] : []),
        Spellcheck.configure({
          enabled: () => spell && settings.spellcheck,
          check: async (words) => {
            const id = manuscript.book?.book_id;
            if (!id) throw new Error('book not loaded');
            return data.spellCheck(id, words);
          },
          // Our dictionary replaces the webview's (which differs per OS); fall back if there is none.
          onSupport: (ok) => editor?.view.dom.setAttribute('spellcheck', String(ok && settings.spellcheck)),
          onMenu: (info) => (menu = info),
          clickMenu: () => (menu?.source === 'click' ? menu : null),
          onDismiss: () => (menu = null),
          onFocusMenu: () => spellMenu?.focusMenu(),
          onFirstFlag: () => {
            // Only the main editor, and only once the stored "seen" flag has been read.
            if (compact || !settings.loaded || settings.spellHintSeen) return;
            spellHint = true;
            void settings.markSpellHintSeen();
            clearTimeout(spellHintTimer);
            spellHintTimer = setTimeout(() => (spellHint = false), 10000);
          }
        })
      ],
      editorProps: {
        attributes: { class: 'prose', 'aria-label': label, spellcheck: 'false' }
      },
      onUpdate: ({ editor }) => onchange(JSON.stringify(stripNullFormat(editor.getJSON()))),
      onTransaction: () => tick++
    });
    barEditor = editor;
  });
  onDestroy(() => { clearTimeout(spellHintTimer); editor?.destroy(); });

  // Broken-link marks follow the list of entries (it loads after the editor mounts).
  $effect(() => {
    const t = wikiLinks?.targets();
    void t;
    // the dispatch bumps `tick`; untracked so this effect doesn't depend on (and re-trigger through) it
    untrack(() => { if (editor && !editor.isDestroyed) refreshWikiLinks(editor.view); });
  });
  // Terms autocorrect must not alter: entry names/aliases and glossary terms (refetched per mount).
  $effect(() => { void dictionary.refresh(manuscript.book?.world_id); });
  // Re-scan when the spell-check setting or the book (and so language / ignore list) changes.
  $effect(() => {
    void settings.spellcheck; void manuscript.book?.book_id;
    if (editor) editor.storage.spellcheck.api?.reset(editor.view);
  });

  async function assetAlt(id: string) {
    return (await data.getAsset(id)).alt_text;
  }

  async function insertImage() {
    const worldId = manuscript.book?.world_id;
    if (!worldId || !editor) return;
    notice = null;
    try {
      const asset = await pickAndImport(worldId);
      if (!asset) return;
      editor.chain().focus().insertImage({ assetId: asset.id }).run();
      // select the new image so its alt-text field appears, and move focus there
      const { doc, selection } = editor.state;
      let best = -1;
      doc.descendants((n, pos) => {
        if (n.type.name === 'image' && n.attrs.assetId === asset.id && (best < 0 || Math.abs(pos - selection.from) < Math.abs(best - selection.from))) best = pos;
      });
      if (best >= 0) {
        editor.commands.setNodeSelection(best);
        requestAnimationFrame(() => altInput?.focus());
      }
    } catch (e) {
      notice = String(e);
    }
  }

  function setImageAttr(name: 'alt' | 'caption', value: string) {
    editor?.chain().updateAttributes('image', { [name]: value.trim() }).run();
  }

  function setBreakStyle(style: SceneBreakStyle | 'default') {
    editor?.chain().focus().setSceneBreakStyle({ style, assetId: style === 'asset' ? (selected?.attrs.assetId as string | null) ?? null : null }).run();
  }

  const sizeRange = `Enter a whole number from ${ORNAMENT_MIN} to ${ORNAMENT_MAX}.`;
  let ownSizeError = $state<string | null>(null);
  let defaultSizeError = $state<string | null>(null);
  /** Whether the selected scene break shows the image ornament (own or inherited), so the size fields apply. */
  const breakIsImage = $derived(
    selected?.type === 'sceneBreak' && effectiveChoice(selected.attrs as { style?: string; assetId?: string | null }, bookStyle.sceneBreak).style === 'asset'
  );
  const selFrom = $derived.by(() => { void tick; return editor?.state.selection.from ?? -1; });
  $effect(() => { void selFrom; ownSizeError = null; defaultSizeError = null; });
  $effect(() => { void bookStyle.sceneBreak.style; void bookStyle.sceneBreak.assetId; defaultSizeError = null; });

  /** A typed size: blank clears (null); a whole number 10 to 100 is valid; anything else is undefined (rejected). */
  function typedSize(raw: string): number | null | undefined {
    if (raw.trim() === '') return null;
    return cleanSize(Number(raw)) ?? undefined;
  }
  /** Unparsable text: <input type=number> reports '' for it, which must not be read as "clear". */
  const unparsable = (el: HTMLInputElement) => el.validity.badInput;
  function setOwnSize(el: HTMLInputElement) {
    const n = unparsable(el) ? undefined : typedSize(el.value);
    // Rejected: show the stored value again, so a rejected number does not linger in the field.
    if (n === undefined) { ownSizeError = sizeRange; el.value = String(cleanSize(selected?.attrs.size) ?? ''); return; }
    ownSizeError = null;
    editor?.chain().focus().setSceneBreakSize(n).run();
  }
  async function setDefaultSize(el: HTMLInputElement | null) {
    const n = el === null ? null : unparsable(el) ? undefined : typedSize(el.value);
    if (n === undefined) { defaultSizeError = sizeRange; if (el) el.value = String(bookStyle.sceneBreak.size ?? ''); return; }
    defaultSizeError = null;
    notice = null;
    try { await bookStyle.setSceneBreakSize(n); }
    catch (e) { notice = String(e); }
  }

  async function chooseBreakImage(forBookDefault: boolean) {
    const worldId = manuscript.book?.world_id;
    if (!worldId || !editor) return;
    notice = null;
    try {
      const asset = await pickAndImport(worldId);
      if (!asset) return;
      if (forBookDefault) await bookStyle.setSceneBreak('asset', asset.id);
      else editor.chain().focus().setSceneBreakStyle({ style: 'asset', assetId: asset.id }).run();
    } catch (e) {
      notice = String(e);
    }
  }

  async function setBookDefault(style: SceneBreakStyle) {
    notice = null;
    try { await bookStyle.setSceneBreak(style, style === 'asset' ? bookStyle.sceneBreak.assetId : null); }
    catch (e) { notice = String(e); }
  }

  // Scene breaks showing the book default re-render when it changes.
  $effect(() => {
    void bookStyle.sceneBreak;
    editor?.storage.sceneBreak.refresh();
  });

  /** Opens the Find bar and puts the cursor in its Find field; selected text (one line, at most 100 characters) becomes the query. */
  async function openFind() {
    if (!find || !editor || editor.isDestroyed) return;
    const { from, to } = editor.state.selection;
    const sel = from === to ? '' : editor.state.doc.textBetween(from, to, '\n').trim();
    if (sel && sel.length <= 100 && !sel.includes('\n') && sel.toLowerCase() !== findBar.query.toLowerCase()) {
      findBar.query = sel;
      findBar.message = '';
    }
    findBar.open = true;
    await nextTick();
    findComp?.focusFind();
  }
  async function closeFind() {
    findBar.open = false;
    if (!editor || editor.isDestroyed) return;
    editor.storage.findReplace.api?.clear(editor.view);
    await nextTick(); // after the bar (which had focus) is removed
    if (!editor.isDestroyed) editor.commands.focus();
  }
  function onWindowKey(e: KeyboardEvent) {
    if (e.defaultPrevented) return;
    const t = e.target as HTMLElement | null;
    // a text field elsewhere on the page (e.g. the chapter breakdown) keeps the browser's own find
    if (t?.closest?.('input, textarea, select, [contenteditable="true"]') && !el?.contains(t) && !t.closest('[role="search"]')) return;
    // `code` too, so the shortcut works on keyboard layouts where that key does not type an 'f'
    if (find && (e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && (e.code === 'KeyF' || e.key.toLowerCase() === 'f')) {
      e.preventDefault();
      void openFind();
    }
  }

  function closeMenu(restoreFocus: boolean) {
    menu = null;
    if (restoreFocus) editor?.commands.focus();
  }
  function replaceWord(suggestion: string) {
    if (!editor || !menu) return;
    editor.view.dispatch(editor.state.tr.insertText(suggestion, menu.from, menu.to));
    closeMenu(true);
  }
  async function addToGlossary() {
    const worldId = manuscript.book?.world_id;
    if (!worldId || !menu) return;
    await data.createGlossaryTerm(worldId, { term: menu.word, ignore_spellcheck: true, protect_from_autocorrect: true });
    await dictionary.refresh(worldId);
    editor?.storage.spellcheck.api?.reset(editor.view);
  }
  function ignoreWord() {
    if (editor && menu) editor.storage.spellcheck.api?.ignore(editor.view, menu.word);
    closeMenu(true);
  }
</script>

<svelte:window onkeydown={onWindowKey} />
<div class="toolbar" role="toolbar" aria-label="Formatting">
  <button disabled={locked} class:on={active('bold')} onclick={() => editor?.chain().focus().toggleBold().run()} aria-label="Bold"><b>B</b></button>
  <button disabled={locked} class:on={active('italic')} onclick={() => editor?.chain().focus().toggleItalic().run()} aria-label="Italic"><i>I</i></button>
  <button disabled={locked} class:on={active('underline')} onclick={() => editor?.chain().focus().toggleUnderline().run()} aria-label="Underline"><u>U</u></button>
  <button disabled={locked} class:on={active('smallCaps')} onclick={() => editor?.chain().focus().toggleMark('smallCaps').run()} aria-label="Small caps">Sc</button>
  <span class="sep"></span>
  <button disabled={locked} class:on={active('heading', { level: 2 })} onclick={() => editor?.chain().focus().toggleHeading({ level: 2 }).run()} aria-label="Heading">H</button>
  <button disabled={locked} class:on={active('bulletList')} onclick={() => editor?.chain().focus().toggleBulletList().run()} aria-label="Bullet list">•</button>
  <button disabled={locked} class:on={active('orderedList')} onclick={() => editor?.chain().focus().toggleOrderedList().run()} aria-label="Numbered list">1.</button>
  <button disabled={locked} class:on={active('blockquote')} onclick={() => editor?.chain().focus().toggleBlockquote().run()} aria-label="Quote">❝</button>
  <button disabled={locked} onclick={() => editor?.chain().focus().insertSceneBreak().run()} aria-label="Scene break">* * *</button>
  <button disabled={locked} class:on={active('letter')} onclick={() => editor?.chain().focus().insertLetter().run()} aria-label="Letter (Ctrl/Cmd+Alt+L)" title="Letter (Ctrl/Cmd+Alt+L)">Letter</button>
  <button disabled={locked} class:on={inThread} onclick={() => editor?.chain().focus().insertTextThread().run()} aria-label="Text thread (Ctrl/Cmd+Alt+T)" title="Text thread (Ctrl/Cmd+Alt+T)">Thread</button>
  {#if !compact}
    <button disabled={locked} onclick={insertImage} aria-label="Insert image">Image</button>
    <span class="sep"></span>
    <button disabled={locked} onclick={() => { if (editor) { moveBlock(editor, -1); editor.commands.focus(); } }} aria-label="Move block up (Alt+Up)">↑</button>
    <button disabled={locked} onclick={() => { if (editor) { moveBlock(editor, 1); editor.commands.focus(); } }} aria-label="Move block down (Alt+Down)">↓</button>
    <span class="sep"></span>
    <!-- `editor` is not reactive (set on mount); reading `tick` re-reads it after each transaction -->
    <ParagraphFormatControl editor={liveEditor()} {tick} defaults={bookStyle.paraDefaults} />
  {/if}
  {#if find}
    <span class="sep"></span>
    <button class:on={findBar.open} onclick={openFind} aria-label="Find and replace" title="Find and replace (Ctrl/Cmd+F)" aria-expanded={findBar.open}>Find</button>
  {/if}
  {#if spellHint}<span class="hint" role="status">Click an underlined word for spelling suggestions</span>{/if}
  <span class="hint">Esc, then Tab to leave the editor{compact ? '' : ' · Alt+↑/↓ moves a block, or drag its handle'}{spell && settings.spellcheck ? ' · click a word or Ctrl/Cmd+. for spelling' : ''}</span>
</div>
{#if find && findBar.open}
  <FindBar bind:this={findComp} editor={barEditor} onclose={closeFind} />
{/if}
{#if inThread}
  <div class="options" role="group" aria-label="Text thread options">
    <span>Enter: next line or message · Enter on an empty message leaves the thread</span>
    <button type="button" disabled={locked} onclick={() => editor?.chain().focus().addThreadMessage().run()}>Add message</button>
    <button type="button" disabled={locked} onclick={() => editor?.chain().focus().switchThreadSide().run()} title="Ctrl/Cmd+Alt+S">Switch side</button>
    <button type="button" disabled={locked} onclick={() => editor?.chain().focus().removeThreadMessage().run()} title="Ctrl/Cmd+Alt+Backspace">Remove message</button>
  </div>
{/if}
{#if selected?.type === 'image'}
  <div class="options" role="group" aria-label="Image options">
    <label>Alt text (required for export)
      <input bind:this={altInput} value={(selected.attrs.alt as string) ?? ''} placeholder="Describe the image"
             onchange={(e) => setImageAttr('alt', e.currentTarget.value)} />
    </label>
    <label>Caption (optional)
      <input value={(selected.attrs.caption as string) ?? ''} onchange={(e) => setImageAttr('caption', e.currentTarget.value)} />
    </label>
    <button type="button" onclick={() => editor?.chain().focus().deleteSelection().run()}>Remove image</button>
  </div>
{:else if selected?.type === 'sceneBreak'}
  <div class="options" role="group" aria-label="Scene break options">
    <label>This scene break
      <select value={selected.attrs.style as string} onchange={(e) => setBreakStyle(e.currentTarget.value as SceneBreakStyle | 'default')}>
        <option value="default">Book default</option>
        <option value="***">* * *</option>
        <option value="fleuron">Fleuron ❦</option>
        <option value="asset">Image</option>
      </select>
    </label>
    {#if selected.attrs.style === 'asset'}
      <button type="button" onclick={() => chooseBreakImage(false)}>{selected.attrs.assetId ? 'Change image…' : 'Choose image…'}</button>
    {/if}
    {#if breakIsImage}
      <label>Size (% of text width)
        <input type="number" min={ORNAMENT_MIN} max={ORNAMENT_MAX} step="1" value={cleanSize(selected.attrs.size) ?? ''}
               placeholder={bookStyle.sceneBreak.size === null ? '' : String(bookStyle.sceneBreak.size)}
               aria-invalid={ownSizeError ? 'true' : undefined} aria-describedby={ownSizeError ? 'sb-own-size-err' : undefined}
               onchange={(e) => setOwnSize(e.currentTarget)} />
      </label>
      <button type="button" onclick={() => { ownSizeError = null; editor?.chain().focus().setSceneBreakSize(null).run(); }}>Use default size</button>
      {#if ownSizeError}<span class="field-error" id="sb-own-size-err" role="alert">{ownSizeError}</span>{/if}
    {/if}
    <span class="sep"></span>
    <label>Book default
      <select value={bookStyle.sceneBreak.style} onchange={(e) => setBookDefault(e.currentTarget.value as SceneBreakStyle)}>
        <option value="***">* * *</option>
        <option value="fleuron">Fleuron ❦</option>
        <option value="asset">Image</option>
      </select>
    </label>
    {#if bookStyle.sceneBreak.style === 'asset'}
      <button type="button" onclick={() => chooseBreakImage(true)}>{bookStyle.sceneBreak.assetId ? 'Change default image…' : 'Choose default image…'}</button>
      <label>Default size (%)
        <input type="number" min={ORNAMENT_MIN} max={ORNAMENT_MAX} step="1" value={bookStyle.sceneBreak.size ?? ''}
               aria-invalid={defaultSizeError ? 'true' : undefined} aria-describedby={defaultSizeError ? 'sb-def-size-err' : undefined}
               onchange={(e) => setDefaultSize(e.currentTarget)} />
      </label>
      <button type="button" onclick={() => setDefaultSize(null)}>Standard size</button>
      {#if defaultSizeError}<span class="field-error" id="sb-def-size-err" role="alert">{defaultSizeError}</span>{/if}
    {/if}
  </div>
{/if}
{#if notice}<div class="notice" role="alert">{notice}</div>{/if}
<p class="sr-only" role="status" aria-live="polite">{announcement}</p>
<!-- the book's paragraph default (CSS variables) applies to chapter text only, not notes or entry bodies -->
<div class="editor" class:compact bind:this={el} style={compact ? undefined : bookStyle.paraDefaultsCss || undefined}></div>
<WikiSuggest ui={suggest} />
{#if menu}
  <!-- keyed on the info object: a new menu (e.g. Mod-. over a click-opened one) remounts, so it refetches suggestions and takes focus -->
  {#key menu}
  <SpellMenu bind:this={spellMenu} info={menu} bookId={manuscript.book?.book_id ?? null} onreplace={replaceWord}
             onaddglossary={addToGlossary} onignore={ignoreWord} onclose={closeMenu} />
  {/key}
{/if}

<style>
  .toolbar { display: flex; flex-wrap: wrap; gap: 0.25rem; align-items: center; padding: 0.4rem 0.75rem; border-bottom: 1px solid var(--divider); background: var(--surface); }
  .toolbar button { min-width: 2rem; height: 2rem; border: 1px solid transparent; border-radius: var(--radius); background: none; color: var(--fg); cursor: pointer; }
  .toolbar button:hover:not(:disabled) { background: var(--hover); }
  .toolbar button:disabled { opacity: 0.45; cursor: default; }
  .toolbar button.on { background: var(--accent-soft); border-color: var(--accent); }
  .options { display: flex; flex-wrap: wrap; gap: 0.6rem; align-items: end; padding: 0.4rem 0.75rem; border-bottom: 1px solid var(--divider); background: var(--accent-soft); font-size: 0.8rem; }
  .field-error { color: var(--danger, #b00020); }
  .options label { display: flex; flex-direction: column; gap: 0.15rem; }
  .options input, .options select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.25rem 0.4rem; min-width: 12rem; }
  .options select { min-width: 0; }
  .options button { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.6rem; cursor: pointer; }
  .notice { padding: 0.4rem 0.75rem; background: #b3261e; color: #fff; font-size: 0.85rem; }
  .sep { width: 1px; height: 1.2rem; background: var(--divider); margin: 0 0.35rem; }
  .hint { margin-left: auto; font-size: 0.75rem; color: var(--muted); }
  .editor { flex: 1; overflow: auto; padding: 2rem 2.5rem; }
  .editor :global(.prose) { max-width: 42rem; margin: 0 auto; outline: none; font-family: var(--font-prose); font-size: calc(var(--font-size-base) * 1.1); 
  /* line-height: var(--line-height); */
  min-height: 60vh; }

  .editor :global(.prose p) { margin: 0 0 0.9em; }
  /* Body paragraphs take the book's paragraph default when it sets a field (variables from paraDefaultsVars);
     fallbacks are the look above. A paragraph's own format is an inline style, so it wins. */
  .editor :global(.prose > p) {
    margin: var(--para-space-before, 0) var(--para-indent-right, 0) var(--para-space-after, 0.9em) var(--para-indent-left, 0);
    text-indent: var(--para-indent-first, 0); 
    line-height: var(--para-line-height, inherit); 
    text-align: var(--para-align, start);
  }
  .editor :global(.scene-break) { text-align: center; margin: 1.5em 0; color: var(--muted); letter-spacing: 0.4em; }
  .editor :global(.scene-break-img) { max-height: 2.5em; max-width: 60%; vertical-align: middle; }
  /* A sized ornament: width is set inline (percent of the text width); height is capped at a third of the text height. */
  .editor :global(.scene-break) { position: relative; }
  .editor :global(.scene-break-handle) { position: absolute; bottom: 0; width: 0.9rem; height: 0.9rem; margin-left: -0.45rem; background: var(--accent, #2563eb); border: 2px solid var(--bg, #fff); border-radius: 2px; cursor: ew-resize; touch-action: none; }
  .editor :global(.scene-break-handle:focus-visible) { outline: 2px solid var(--accent, #2563eb); outline-offset: 2px; }
  .sr-only { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0; }
  .editor :global(.scene-break-img.sized) { max-width: 100%; max-height: calc(var(--page-text-h, 100vh) / 3); height: auto; }
  .editor :global(.wf-image) { margin: 1.2em 0; text-align: center; }
  .editor :global(.wf-image img) { max-width: 100%; height: auto; border-radius: 2px; }
  .editor :global(.wf-image img:not([src])) { display: none; }
  .editor :global(.wf-image.broken)::before { content: 'Image unavailable'; display: block; padding: 1rem; border: 1px dashed var(--divider); color: var(--muted); font-size: 0.85rem; }
  .editor :global(.wf-image.no-alt) { outline: 2px dashed var(--accent); outline-offset: 4px; }
  .editor :global(.wf-image.no-alt)::after { content: 'Alt text missing'; display: block; font-size: 0.75rem; color: var(--muted); }
  .editor :global(.wf-image figcaption) { font-size: 0.85rem; color: var(--muted); margin-top: 0.3em; }
  /* Custom blocks (letters, text threads); colours come from the theme variables. */
  .editor :global(.letter) { margin: 1.2em 0; padding: 0.9em 1.4em 0.3em; margin-left: 2rem; margin-right: 2rem; background: var(--surface); border: 1px solid var(--divider); border-left: 4px solid var(--accent); border-radius: 3px; }
  .editor :global(.letter p) { text-indent: 0; }
  .editor :global(.text-thread) { margin: 1.2em 0; display: flex; flex-direction: column; gap: 0.5rem; font-family: var(--font-ui, inherit); font-size: 0.95em; line-height: 1.4; }
  .editor :global(.thread-message) { max-width: 75%; padding: 0.4rem 0.8rem; border-radius: 14px; background: var(--surface); border: 1px solid var(--divider); align-self: flex-start; }
  .editor :global(.thread-message[data-side='right']) { align-self: flex-end; background: var(--accent-soft); border-color: var(--accent); }
  .editor :global(.thread-sender) { font-weight: 700; font-size: 0.8em; color: var(--muted); min-height: 1.2em; }
  .editor :global(.thread-body) { min-height: 1.4em; }
  .editor :global(.thread-sender:has(> .ProseMirror-trailingBreak:only-child))::before,
  .editor :global(.thread-body:has(> .ProseMirror-trailingBreak:only-child))::before { content: attr(data-placeholder); color: var(--muted); font-weight: 400; font-style: italic; position: absolute; pointer-events: none; }
  /* Wiki links: a link-like chip; broken ones are dashed and carry a "?" so colour is not the only cue. */
  .editor :global(.wikilink) { color: var(--accent); background: var(--accent-soft); border-radius: 3px; padding: 0 0.15em; cursor: default; }
  .editor :global(.wikilink-broken) { color: var(--muted); background: none; text-decoration: underline dashed; }
  .editor :global(.wikilink-broken)::after { content: '?'; font-size: 0.7em; vertical-align: super; font-weight: 700; }
  .editor :global(.prose blockquote) { border-left: 3px solid var(--divider); margin-left: 0; padding-left: 1rem; color: var(--muted); }
  /* Spelling: wavy underline (shape, not just colour). */
  .editor :global(.spell-error) { text-decoration: underline wavy var(--spell, #c0392b); text-decoration-thickness: 1.5px; text-underline-offset: 3px; }
  /* Find: background plus underline, so the current match is not shown by colour alone. */
  .editor :global(.find-match) { background: var(--accent-soft); border-radius: 2px; }
  .editor :global(.find-current) { background: var(--accent); color: var(--bg); text-decoration: underline; text-decoration-thickness: 2px; text-underline-offset: 3px; }
  /* Block drag handle: a gutter glyph drawn by CSS (see blockHandles.ts). */
  .editor:not(.compact) :global(.prose > *:not(.ProseMirror-gapcursor)) { position: relative; }
  .editor:not(.compact) :global(.prose > *:not(.ProseMirror-gapcursor)::before) {
    content: '\2807' / ''; position: absolute; left: -2rem; top: 0.15em; width: 1.6rem; height: 1.6rem; line-height: 1.6rem; text-align: center;
    font-size: 1.1rem; color: var(--muted); opacity: 0; cursor: grab; border-radius: var(--radius); user-select: none;
  }
  .editor:not(.compact) :global(.prose > *:hover::before), .editor:not(.compact) :global(.prose > .ProseMirror-selectednode::before) { opacity: 1; }
  .editor :global(.ProseMirror-selectednode) { outline: 2px solid var(--accent); outline-offset: 2px; }
  .editor.compact { flex: none; padding: 0.75rem; border-bottom: 1px solid var(--divider); }
  .editor.compact :global(.prose) { max-width: none; margin: 0; min-height: 9rem; font-size: var(--font-size-base); }
</style>
