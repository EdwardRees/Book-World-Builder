<script lang="ts">
  /**
   * The place-specific sections of a place page: what it contains, who lives, rules and is based there, and
   * where it is on the map. (Chapters where it appears are the common "Appears in chapters" section.)
   *
   * The map snippet is deliberately a light card, not a rendered map: it names the map, shows a small
   * locator diagram of where the pin or region sits (a dot at its position in a frame of the map's shape),
   * and links into the atlas at that spot. That needs no image decoding (map images can be huge) and works
   * unchanged in the static export.
   */
  import { typeLabel } from '$lib/world';
  import type { PlacePageData } from './page';
  import type { PlaceOccupant } from '$lib/types';

  let {
    place,
    href,
    atlasHref = null
  }: {
    place: PlacePageData;
    href: (id: string, slug?: string) => string;
    /** URL of the atlas at a map (and an item on it); null hides the links (e.g. where there is no atlas). */
    atlasHref?: ((mapId: string, itemId?: string) => string) | null;
  } = $props();

  const groups = $derived(
    [
      { id: 'residents', label: 'Notable residents', list: place.residents },
      { id: 'rulers', label: 'Ruled by', list: place.rulers },
      { id: 'based', label: 'Based here', list: place.basedHere }
    ].filter((g) => g.list.length > 0) as { id: string; label: string; list: PlaceOccupant[] }[]
  );
  const pct = (v: number) => Math.round(Math.min(1, Math.max(0, v)) * 100);
  const itemKind = (k: string) => (k === 'pin' ? 'Pin' : k === 'region' ? 'Region' : 'Path');
  const hasMaps = $derived(place.maps.maps.length > 0 || place.maps.items.length > 0);
</script>

{#if place.children.length}
  <section aria-labelledby="contains-h">
    <h2 id="contains-h">Contains</h2>
    <ul class="plain">
      {#each place.children as c (c.id)}
        <li>
          <a href={href(c.id, c.slug)}>{c.name}</a>
          {#if c.subtype}<span class="meta">{c.subtype}</span>{/if}
          {#if c.child_count}<span class="meta">{c.child_count} {c.child_count === 1 ? 'place' : 'places'} inside</span>{/if}
          {#if c.summary}<p class="sum">{c.summary}</p>{/if}
        </li>
      {/each}
    </ul>
  </section>
{/if}

{#each groups as g (g.id)}
  <section aria-labelledby="{g.id}-h">
    <h2 id="{g.id}-h">{g.label}</h2>
    <ul class="plain">
      {#each g.list as o (o.entry_id)}
        <li>
          <a href={href(o.entry_id, o.slug)}>{o.name}</a>
          <span class="meta">{typeLabel(o.type)}</span>
          {#if o.label}<span class="meta">{o.label}</span>{/if}
          {#if o.description}<span class="meta">{o.description}</span>{/if}
        </li>
      {/each}
    </ul>
  </section>
{/each}

{#if hasMaps}
  <section aria-labelledby="map-h">
    <h2 id="map-h">On the map</h2>
    <ul class="cards">
      {#each place.maps.items as i (i.item_id)}
        <li class="card">
          <svg viewBox="0 0 120 80" width="120" height="80" role="img"
               aria-label="Locator: about {pct(i.x)}% from the left and {pct(i.y)}% from the top of {i.map_name}">
            <rect x="1" y="1" width="118" height="78" rx="4" style="fill: var(--bg); stroke: var(--divider)" />
            <path d="M{1 + i.x * 118} 1V79M1 {1 + i.y * 78}H119" style="stroke: var(--divider); stroke-dasharray: 2 3" />
            <circle cx={1 + i.x * 118} cy={1 + i.y * 78} r="5" style="fill: var(--accent); stroke: var(--bg); stroke-width: 1.5" />
          </svg>
          <div>
            <p class="what"><strong>{i.label || `Unnamed ${i.kind}`}</strong> <span class="meta">{itemKind(i.kind)} on {i.map_name}</span></p>
            {#if atlasHref}<a href={atlasHref(i.map_id, i.item_id)}>Open in atlas</a>{/if}
          </div>
        </li>
      {/each}
      {#each place.maps.maps as m (m.id)}
        <li class="card">
          <div>
            <p class="what"><strong>{m.name}</strong> <span class="meta">a map of this place</span></p>
            {#if atlasHref}<a href={atlasHref(m.id)}>Open in atlas</a>{/if}
          </div>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  h2 { font-size: 1.05rem; margin: 0 0 0.4rem; }
  .plain { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.35rem; }
  .meta { color: var(--muted); font-size: 0.8rem; margin-left: 0.4rem; }
  .sum { margin: 0.1rem 0 0; font-size: 0.9rem; color: var(--muted); }
  a { color: var(--accent); }
  .cards { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 0.75rem; }
  .card { display: flex; gap: calc(0.75rem * var(--density)); align-items: center; border: 1px solid var(--divider); border-radius: calc(var(--radius) * 2); background: var(--surface); padding: calc(0.5rem * var(--density)) calc(0.75rem * var(--density)); }
  .what { margin: 0 0 0.2rem; }
</style>
