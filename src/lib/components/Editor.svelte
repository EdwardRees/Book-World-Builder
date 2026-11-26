<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { Editor } from '@tiptap/core';
  import StarterKit from '@tiptap/starter-kit';
  import Typography from '@tiptap/extension-typography';
  import { SmallCaps } from '$lib/editor/extensions/smallCaps';
  import { SceneBreak } from '$lib/editor/extensions/sceneBreak';
  import { Indent } from '$lib/editor/extensions/indent';

  let {
    content,
    onchange,
    tabIndent = true,
    label = 'Chapter text',
    compact = false
  }: { content: string; onchange: (json: string) => void; tabIndent?: boolean; label?: string; compact?: boolean } = $props();

  let el: HTMLDivElement;
  let editor: Editor | undefined;
  let tick = $state(0);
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
        Typography,
        SmallCaps,
        SceneBreak,
        Indent.configure({ enabled: () => tabIndent })
      ],
      editorProps: {
        attributes: { class: 'prose', 'aria-label': label, spellcheck: 'true' }
      },
      onUpdate: ({ editor }) => onchange(JSON.stringify(editor.getJSON())),
      onTransaction: () => tick++
    });
  });
  onDestroy(() => editor?.destroy());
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
  <span class="hint">Esc, then Tab to leave the editor</span>
</div>
<div class="editor" class:compact bind:this={el}></div>

<style>
  .toolbar { display: flex; gap: 0.25rem; align-items: center; padding: 0.4rem 0.75rem; border-bottom: 1px solid var(--border); background: var(--surface); }
  .toolbar button { min-width: 2rem; height: 2rem; border: 1px solid transparent; border-radius: 4px; background: none; color: var(--fg); cursor: pointer; }
  .toolbar button:hover { background: var(--hover); }
  .toolbar button.on { background: var(--accent-soft); border-color: var(--accent); }
  .sep { width: 1px; height: 1.2rem; background: var(--border); margin: 0 0.35rem; }
  .hint { margin-left: auto; font-size: 0.75rem; color: var(--muted); }
  .editor { flex: 1; overflow: auto; padding: 2rem 1rem; }
  .editor :global(.prose) { max-width: 42rem; margin: 0 auto; outline: none; font-family: var(--font-prose); font-size: 1.1rem; line-height: 1.7; min-height: 60vh; }
  .editor :global(.prose p) { margin: 0 0 0.9em; }
  .editor :global(.scene-break) { text-align: center; margin: 1.5em 0; color: var(--muted); letter-spacing: 0.4em; }
  .editor :global(.prose blockquote) { border-left: 3px solid var(--border); margin-left: 0; padding-left: 1rem; color: var(--muted); }
  .editor.compact { flex: none; padding: 0.75rem; border-bottom: 1px solid var(--border); }
  .editor.compact :global(.prose) { max-width: none; margin: 0; min-height: 9rem; font-size: 1rem; }
</style>
