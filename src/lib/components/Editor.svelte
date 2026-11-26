<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { Editor } from '@tiptap/core';
  import StarterKit from '@tiptap/starter-kit';
  import { SmallCaps } from '$lib/editor/extensions/smallCaps';
  import { SceneBreak } from '$lib/editor/extensions/sceneBreak';
  import { Indent, moveBlock } from '$lib/editor/extensions/indent';
  import { ProtectedTypography } from '$lib/editor/extensions/protectedTypography';
  import { BlockHandles } from '$lib/editor/extensions/blockHandles';
  import { Spellcheck, type SpellMenuInfo } from '$lib/editor/extensions/spellcheck';
  import SpellMenu from '$lib/components/SpellMenu.svelte';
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
    spell = true
  }: {
    content: string; onchange: (json: string) => void;
    /** Overrides the app setting (the chapter notes editor passes false). */
    tabIndent?: boolean; label?: string; compact?: boolean;
    /** Dictionary spell-check (also needs the app setting on). */
    spell?: boolean;
  } = $props();

  let el: HTMLDivElement;
  let editor: Editor | undefined;
  let tick = $state(0);
  let menu = $state<SpellMenuInfo | null>(null);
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
        SceneBreak,
        Indent.configure({ enabled: () => tabIndent ?? settings.tabIndent }),
        ...(compact ? [] : [BlockHandles]),
        Spellcheck.configure({
          enabled: () => spell && settings.spellcheck,
          check: async (words) => {
            const id = manuscript.book?.book_id;
            if (!id) throw new Error('book not loaded');
            return data.spellCheck(id, words);
          },
          // Our dictionary replaces the webview's (which differs per OS); fall back if there is none.
          onSupport: (ok) => editor?.view.dom.setAttribute('spellcheck', String(ok && settings.spellcheck)),
          onMenu: (info) => (menu = info)
        })
      ],
      editorProps: {
        attributes: { class: 'prose', 'aria-label': label, spellcheck: 'false' }
      },
      onUpdate: ({ editor }) => onchange(JSON.stringify(editor.getJSON())),
      onTransaction: () => tick++
    });
  });
  onDestroy(() => editor?.destroy());

  // Terms autocorrect must not alter: entry names/aliases and glossary terms (refetched per mount).
  $effect(() => { void dictionary.refresh(manuscript.book?.world_id); });
  // Re-scan when the spell-check setting or the book (and so language / ignore list) changes.
  $effect(() => {
    void settings.spellcheck; void manuscript.book?.book_id;
    if (editor) editor.storage.spellcheck.api?.reset(editor.view);
  });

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

<div class="toolbar" role="toolbar" aria-label="Formatting">
  <button class:on={active('bold')} onclick={() => editor?.chain().focus().toggleBold().run()} aria-label="Bold"><b>B</b></button>
  <button class:on={active('italic')} onclick={() => editor?.chain().focus().toggleItalic().run()} aria-label="Italic"><i>I</i></button>
  <button class:on={active('underline')} onclick={() => editor?.chain().focus().toggleUnderline().run()} aria-label="Underline"><u>U</u></button>
  <button class:on={active('smallCaps')} onclick={() => editor?.chain().focus().toggleMark('smallCaps').run()} aria-label="Small caps">Sc</button>
  <span class="sep"></span>
  <button class:on={active('heading', { level: 2 })} onclick={() => editor?.chain().focus().toggleHeading({ level: 2 }).run()} aria-label="Heading">H</button>
  <button class:on={active('bulletList')} onclick={() => editor?.chain().focus().toggleBulletList().run()} aria-label="Bullet list">•</button>
  <button class:on={active('orderedList')} onclick={() => editor?.chain().focus().toggleOrderedList().run()} aria-label="Numbered list">1.</button>
  <button class:on={active('blockquote')} onclick={() => editor?.chain().focus().toggleBlockquote().run()} aria-label="Quote">❝</button>
  <button onclick={() => editor?.chain().focus().insertSceneBreak().run()} aria-label="Scene break">* * *</button>
  {#if !compact}
    <span class="sep"></span>
    <button onclick={() => { if (editor) { moveBlock(editor, -1); editor.commands.focus(); } }} aria-label="Move block up (Alt+Up)">↑</button>
    <button onclick={() => { if (editor) { moveBlock(editor, 1); editor.commands.focus(); } }} aria-label="Move block down (Alt+Down)">↓</button>
  {/if}
  <span class="hint">Esc, then Tab to leave the editor{compact ? '' : ' · Alt+↑/↓ moves a block, or drag its handle'}{spell && settings.spellcheck ? ' · Ctrl/Cmd+. for spelling' : ''}</span>
</div>
<div class="editor" class:compact bind:this={el}></div>
{#if menu}
  <SpellMenu info={menu} bookId={manuscript.book?.book_id ?? null} onreplace={replaceWord}
             onaddglossary={addToGlossary} onignore={ignoreWord} onclose={closeMenu} />
{/if}

<style>
  .toolbar { display: flex; flex-wrap: wrap; gap: 0.25rem; align-items: center; padding: 0.4rem 0.75rem; border-bottom: 1px solid var(--border); background: var(--surface); }
  .toolbar button { min-width: 2rem; height: 2rem; border: 1px solid transparent; border-radius: 4px; background: none; color: var(--fg); cursor: pointer; }
  .toolbar button:hover { background: var(--hover); }
  .toolbar button.on { background: var(--accent-soft); border-color: var(--accent); }
  .sep { width: 1px; height: 1.2rem; background: var(--border); margin: 0 0.35rem; }
  .hint { margin-left: auto; font-size: 0.75rem; color: var(--muted); }
  .editor { flex: 1; overflow: auto; padding: 2rem 2.5rem; }
  .editor :global(.prose) { max-width: 42rem; margin: 0 auto; outline: none; font-family: var(--font-prose); font-size: 1.1rem; line-height: 1.7; min-height: 60vh; }
  .editor :global(.prose p) { margin: 0 0 0.9em; }
  .editor :global(.scene-break) { text-align: center; margin: 1.5em 0; color: var(--muted); letter-spacing: 0.4em; }
  .editor :global(.prose blockquote) { border-left: 3px solid var(--border); margin-left: 0; padding-left: 1rem; color: var(--muted); }
  /* Spelling: wavy underline (shape, not just colour). */
  .editor :global(.spell-error) { text-decoration: underline wavy var(--spell, #c0392b); text-decoration-thickness: 1.5px; text-underline-offset: 3px; }
  /* Block drag handle: a gutter glyph drawn by CSS (see blockHandles.ts). */
  .editor:not(.compact) :global(.prose > *:not(.ProseMirror-gapcursor)) { position: relative; }
  .editor:not(.compact) :global(.prose > *:not(.ProseMirror-gapcursor)::before) {
    content: '\2807' / ''; position: absolute; left: -2rem; top: 0.15em; width: 1.6rem; height: 1.6rem; line-height: 1.6rem; text-align: center;
    font-size: 1.1rem; color: var(--muted); opacity: 0; cursor: grab; border-radius: 4px; user-select: none;
  }
  .editor:not(.compact) :global(.prose > *:hover::before), .editor:not(.compact) :global(.prose > .ProseMirror-selectednode::before) { opacity: 1; }
  .editor :global(.ProseMirror-selectednode) { outline: 2px solid var(--accent); outline-offset: 2px; }
  .editor.compact { flex: none; padding: 0.75rem; border-bottom: 1px solid var(--border); }
  .editor.compact :global(.prose) { max-width: none; margin: 0; min-height: 9rem; font-size: 1rem; }
</style>
