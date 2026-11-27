<script lang="ts">
  /**
   * The entry's infobox: its template's fields with their values. Link-typed fields (kind 'entry-link') hold an
   * entry id and render as a link to that entry's page, so a place's "ruler" can point at a character.
   * Stored fields the template doesn't define are listed after the template's (nothing is hidden).
   */
  import { fieldText, humanizeKey, listItems, orphanFields, type EntryTemplate } from '$lib/templates';
  import type { ListItem } from '$lib/types';
  import type { ResolvedLink } from './links';

  let {
    template,
    fields,
    lookup,
    href,
    title = null
  }: {
    template: EntryTemplate | null;
    fields: Record<string, unknown>;
    /** Entry id -> target, for link-typed fields. */
    lookup: (id: string) => ResolvedLink | null;
    href: (id: string, slug: string) => string;
    /** Heading override; defaults to the template's name. */
    title?: string | null;
  } = $props();

  interface Row { key: string; label: string; kind: string; text: string; id?: string; items?: ListItem[] }

  const rows = $derived.by((): Row[] => {
    const out: Row[] = [];
    for (const f of template?.fields ?? []) {
      if (f.kind === 'list') {
        const items = listItems(fields, f.key);
        if (items.length) out.push({ key: f.key, label: f.label, kind: 'list', text: '', items });
        continue;
      }
      const text = fieldText(fields, f.key).trim();
      if (!text) continue;
      out.push({ key: f.key, label: f.label, kind: f.kind, text: f.kind === 'number' && !isNaN(Number(text)) ? Number(text).toLocaleString() : text, id: f.kind === 'entry-link' ? text : undefined });
    }
    for (const [k, v] of orphanFields(fields, template)) out.push({ key: k, label: humanizeKey(k), kind: 'text', text: v });
    return out;
  });
</script>

{#if rows.length}
  <aside class="infobox" aria-label="{title ?? template?.name ?? 'Details'}">
    <h2>{title ?? template?.name ?? 'Details'}</h2>
    <dl>
      {#each rows as r (r.key)}
        {@const target = r.id ? lookup(r.id) : null}
        <div class="row">
          <dt>{r.label}</dt>
          <dd class:long={r.kind === 'longtext'}>
            {#if r.items}
              <ul class="items">
                {#each r.items as it}<li>{it.text}{#if it.note}<span class="note">{' – '}{it.note}</span>{/if}</li>{/each}
              </ul>
            {:else if r.kind === 'entry-link'}
              {#if target}<a href={href(target.id, target.slug)}>{target.name}</a>
              {:else}<span class="gone">Unknown or deleted entry<span class="sr-only"> (link no longer resolves)</span></span>{/if}
            {:else}{r.text}{/if}
          </dd>
        </div>
      {/each}
    </dl>
  </aside>
{/if}

<style>
  .infobox { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 2); background: var(--surface); padding: calc(0.75rem * var(--density)) calc(1rem * var(--density)); }
  h2 { margin: 0 0 0.5rem; font-size: 0.85rem; text-transform: uppercase; letter-spacing: 0.06em; color: var(--muted); }
  dl { margin: 0; display: grid; gap: 0.5rem; }
  .row { display: grid; gap: 0.1rem; }
  dt { font-size: 0.78rem; color: var(--muted); }
  dd { margin: 0; overflow-wrap: anywhere; }
  dd.long { white-space: pre-wrap; }
  ul.items { margin: 0; padding-left: 1.1rem; }
  .note { color: var(--muted); font-size: 0.9em; }
  a { color: var(--accent); }
  .gone { color: var(--muted); text-decoration: underline dashed; }
  .sr-only { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0; }
</style>
