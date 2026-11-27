<script lang="ts">
  import { onMount } from 'svelte';
  import { data } from '$lib/data';
  import { resolveTemplate, fieldText, orphanFields, humanizeKey } from '$lib/templates';
  import { chapterRefLabel, groupByBook, typeLabel } from '$lib/world';
  import type { Appearance, Entry, EntrySummary, TemplateRecord } from '$lib/types';

  let {
    entryId,
    currentChapterId = null,
    onclose,
    onopenchapter
  }: {
    entryId: string;
    currentChapterId?: string | null;
    onclose: () => void;
    onopenchapter: (chapterId: string) => void;
  } = $props();

  let entry = $state<Entry | null>(null);
  let appearances = $state<Appearance[]>([]);
  const multiBook = $derived(new Set(appearances.map((a) => a.book_id)).size > 1);
  let error = $state<string | null>(null);
  let heading: HTMLHeadingElement | undefined = $state();
  let custom = $state<TemplateRecord[]>([]);
  let names = $state<Record<string, string>>({});

  onMount(async () => {
    try {
      [entry, appearances] = await Promise.all([data.getEntry(entryId), data.entryAppearances(entryId)]);
      // Template details may link to other entries (stored as ids): fetch names and any author templates.
      const [tpls, list]: [TemplateRecord[], EntrySummary[]] = await Promise.all([data.listTemplates(entry.world_id), data.listEntries(entry.world_id)]);
      custom = tpls;
      names = Object.fromEntries(list.map((e) => [e.id, e.name]));
      // Move focus to the panel so keyboard and screen-reader users land on it.
      queueMicrotask(() => heading?.focus());
    } catch (e) {
      error = String(e);
    }
  });

  // Infobox: templated fields first (labelled), then any other stored fields.
  const infobox = $derived.by(() => {
    if (!entry) return [] as { label: string; value: string }[];
    const tpl = resolveTemplate(entry.template_ref, entry.type, entry.subtype, custom);
    const rows = (tpl?.fields ?? []).map((f) => {
      const raw = fieldText(entry!.fields, f.key);
      return { label: f.label, value: f.kind === 'entry-link' ? (names[raw] ?? '') : raw };
    });
    for (const [k, v] of orphanFields(entry.fields, tpl)) rows.push({ label: humanizeKey(k), value: v });
    return rows.filter((r) => r.value.trim() !== '');
  });
</script>

<section class="panel" aria-label="Character panel">
  <div class="top">
    <h2 bind:this={heading} tabindex="-1">{entry?.name ?? 'Loading…'}</h2>
    <button type="button" onclick={onclose} aria-label="Close panel">Close</button>
  </div>
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  {#if entry}
    <p class="type">{typeLabel(entry.type)}{entry.subtype ? ` · ${entry.subtype}` : ''}</p>
    {#if entry.summary}<p class="summary">{entry.summary}</p>{/if}

    {#if entry.aliases.length > 1}
      <h3>Also known as</h3>
      <ul class="plain">
        {#each entry.aliases.filter((a) => a.kind !== 'primary') as a (a.id)}
          <li>{a.alias} <span class="muted">({a.kind}{a.ambiguous ? ', ambiguous' : ''})</span></li>
        {/each}
      </ul>
    {/if}

    {#if infobox.length}
      <h3>Details</h3>
      <dl>
        {#each infobox as r (r.label)}<dt>{r.label}</dt><dd>{r.value}</dd>{/each}
      </dl>
    {/if}

    <h3>Appears in chapters</h3>
    {#if appearances.length === 0}
      <p class="muted">Not mentioned in any chapter yet.</p>
    {:else}
      {#each groupByBook(appearances) as g (g.book_id)}
        {#if multiBook}<h4 class="book-h">{g.book_title}</h4>{/if}
        <ul class="plain">
          {#each g.items as a (a.chapter_id)}
            <li>
              <button type="button" class="link" onclick={() => onopenchapter(a.chapter_id)}
                      aria-current={a.chapter_id === currentChapterId ? 'true' : undefined}>{chapterRefLabel(a)}</button>
              <span class="muted">×{a.mention_count}</span>
            </li>
          {/each}
        </ul>
      {/each}
    {/if}

    <p class="open"><a href={`/wiki/${encodeURIComponent(entry.slug)}`}>View wiki page</a> · <a href={`/world?entry=${encodeURIComponent(entry.id)}`}>Open in World</a></p>
  {/if}
</section>

<style>
  .panel { font-size: 0.9rem; }
  .top { display: flex; justify-content: space-between; align-items: center; gap: 0.5rem; }
  h2 { margin: 0; font-size: 1.1rem; } h2:focus { outline: 2px solid var(--accent); outline-offset: 2px; }
  h3 { margin: 1rem 0 0.3rem; font-size: 0.75rem; text-transform: uppercase; letter-spacing: 0.05em; color: var(--muted); }
  .type, .muted { color: var(--muted); } .type { margin: 0.2rem 0 0.5rem; }
  .summary { margin: 0.3rem 0; }
  .book-h { margin: 0.4rem 0 0.1rem; font-size: 0.8rem; color: var(--muted); }
  ul.plain { list-style: none; margin: 0; padding: 0; } ul.plain li { padding: 0.15rem 0; }
  dl { margin: 0; } dt { font-size: 0.75rem; color: var(--muted); margin-top: 0.4rem; } dd { margin: 0; white-space: pre-wrap; }
  button { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.2rem 0.6rem; cursor: pointer; }
  button:hover { background: var(--hover); }
  button.link { border: 0; background: none; padding: 0; color: var(--accent); text-decoration: underline; text-align: left; }
  button.link[aria-current] { font-weight: 600; }
  .open { margin-top: 1rem; } .open a { color: var(--accent); }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 0.6rem; border-radius: var(--radius); }
</style>
