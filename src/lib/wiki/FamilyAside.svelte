<script lang="ts">
  /**
   * A character's family in the side column, under the infobox: parents, partners, children, siblings and
   * half-siblings, plus any house they belong to. Siblings are recorded directly (sibling links); the rest is
   * computed from parent links, partnerships and those sibling links.
   * Non-biological links and ended partnerships are named in words, never shown by styling alone.
   */
  import type { CharacterMembership, CharacterRelatives, LinkedRelative, PartnerRelative } from '$lib/types';

  let {
    relatives,
    houses = [],
    href,
    familyHref = null
  }: {
    relatives: CharacterRelatives;
    /** The character's memberships of family (house) entries; the role says how (by blood, by marriage...). */
    houses?: CharacterMembership[];
    href: (id: string, slug?: string) => string;
    /** Where the family tree for this character lives; null hides the link. */
    familyHref?: string | null;
  } = $props();

  interface Row { key: string; id: string; name: string; slug: string; note: string }
  const linked = (l: LinkedRelative): Row => ({ key: l.link_id, id: l.id, name: l.name, slug: l.slug, note: l.kind === 'biological' ? '' : l.kind });
  const partner = (p: PartnerRelative): Row => ({
    key: p.partnership_id, id: p.id, name: p.name, slug: p.slug,
    note: p.ended ? `${p.kind}, ended${p.end_reason ? ` (${p.end_reason})` : ''}` : p.kind
  });
  const plain = (r: { id: string; name: string; slug: string }): Row => ({ key: r.id, id: r.id, name: r.name, slug: r.slug, note: '' });

  const rows = $derived(
    [
      { label: 'Parents', list: relatives.parents.map(linked) },
      { label: 'Partners', list: relatives.partners.map(partner) },
      { label: 'Children', list: relatives.children.map(linked) },
      { label: 'Siblings', list: relatives.siblings.map(plain) },
      { label: 'Half-siblings', list: relatives.half_siblings.map(plain) }
    ].filter((r) => r.list.length > 0)
  );
  const houseRows = $derived(houses.filter((h) => h.group_type === 'family'));
</script>

{#if rows.length || houseRows.length}
  <aside class="family" aria-label="Family">
    <h2>Family</h2>
    <dl>
      {#each houseRows as h (h.id)}
        <div class="row">
          <dt>House</dt>
          <dd><a href={href(h.group_id)}>{h.group_name}</a>{#if h.role} <span class="note">({h.role})</span>{/if}</dd>
        </div>
      {/each}
      {#each rows as r (r.label)}
        <div class="row">
          <dt>{r.label}</dt>
          <dd>
            <ul>
              {#each r.list as x (x.key)}
                <li><a href={href(x.id, x.slug)}>{x.name}</a>{#if x.note} <span class="note">({x.note})</span>{/if}</li>
              {/each}
            </ul>
          </dd>
        </div>
      {/each}
    </dl>
    {#if familyHref}<p class="tree"><a href={familyHref}>View the family tree</a></p>{/if}
  </aside>
{/if}

<style>
  .family { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 2); background: var(--surface); padding: calc(0.75rem * var(--density)) calc(1rem * var(--density)); }
  h2 { margin: 0 0 0.5rem; font-size: 0.85rem; text-transform: uppercase; letter-spacing: 0.06em; color: var(--muted); }
  dl { margin: 0; display: grid; gap: 0.5rem; }
  .row { display: grid; gap: 0.1rem; }
  dt { font-size: 0.78rem; color: var(--muted); }
  dd { margin: 0; overflow-wrap: anywhere; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.1rem; }
  a { color: var(--accent); }
  .note { color: var(--muted); font-size: 0.85rem; }
  .tree { margin: 0.6rem 0 0; font-size: 0.9rem; }
</style>
