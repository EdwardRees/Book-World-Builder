<script lang="ts">
  /**
   * The "Family" section of a character page: the wider family the infobox doesn't have room for
   * (grandparents, aunts and uncles, cousins, step-siblings, in-laws) and a link to the family tree.
   * Shown only when there is something to say.
   */
  import type { CharacterRelatives, Relative } from '$lib/types';

  let {
    relatives,
    name,
    href,
    familyHref = null
  }: {
    relatives: CharacterRelatives;
    name: string;
    href: (id: string, slug?: string) => string;
    familyHref?: string | null;
  } = $props();

  const groups = $derived(
    [
      { label: 'Grandparents', list: relatives.grandparents },
      { label: 'Aunts and uncles', list: relatives.aunts_uncles },
      { label: 'Cousins', list: relatives.cousins },
      { label: 'Step-siblings', list: relatives.step_siblings },
      { label: 'In-laws', list: relatives.in_laws }
    ].filter((g) => g.list.length > 0) as { label: string; list: Relative[] }[]
  );
  const any = $derived(
    groups.length > 0 || relatives.parents.length + relatives.partners.length + relatives.children.length + relatives.siblings.length + relatives.half_siblings.length > 0
  );
</script>

{#if any}
  <section aria-labelledby="family-h">
    <h2 id="family-h">Family</h2>
    {#if groups.length}
      <dl>
        {#each groups as g (g.label)}
          <div class="row">
            <dt>{g.label}</dt>
            <dd>{#each g.list as r, i (r.id)}{i ? ', ' : ''}<a href={href(r.id, r.slug)}>{r.name}</a>{/each}</dd>
          </div>
        {/each}
      </dl>
    {:else}
      <p class="muted">No wider family is recorded for {name} yet.</p>
    {/if}
    {#if familyHref}<p><a class="tree" href={familyHref}>View {name}’s family tree</a></p>{/if}
  </section>
{/if}

<style>
  h2 { font-size: 1.05rem; margin: 0 0 0.4rem; }
  dl { margin: 0 0 0.5rem; display: grid; gap: 0.3rem; }
  .row { display: flex; gap: 0.6rem; flex-wrap: wrap; }
  dt { color: var(--muted); font-size: 0.85rem; min-width: 8.5rem; }
  dd { margin: 0; }
  p { margin: 0.3rem 0 0; }
  .muted { color: var(--muted); font-size: 0.9rem; }
  a { color: var(--accent); }
</style>
