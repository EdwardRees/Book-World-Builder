<script lang="ts">
  /**
   * An entry's wiki page, composed of pure section components. Props in, callbacks out: no stores, no data
   * adapter, so the V2 static export can render the same page from a snapshot.
   *
   * Extension points (Snippets), so later steps slot in without touching this file's callers much:
   *  - `lead`: right under the title block.
   *  - `aside`: in the side column under the infobox.
   *  - `sections`: after relationships, before appearances.
   * `bookStates` is plain data for the "In each book" section (the route decides what may be shown).
   * The built-in family (characters, step 14) and place (step 15) sections are rendered from `page.relatives`
   * and `page.place`; the snippets remain for hosts that want to add more.
   */
  import type { Snippet } from 'svelte';
  import Infobox from './Infobox.svelte';
  import EntryBody from './EntryBody.svelte';
  import Relations from './Relations.svelte';
  import AppearsIn from './AppearsIn.svelte';
  import Backlinks from './Backlinks.svelte';
  import TagList from './TagList.svelte';
  import FamilyAside from './FamilyAside.svelte';
  import FamilySection from './FamilySection.svelte';
  import PlaceBreadcrumb from './PlaceBreadcrumb.svelte';
  import PlaceSections from './PlaceSections.svelte';
  import { normalizeTarget, type ResolvedLink } from './links';
  import { typeLabel } from '$lib/world';
  import BookStatesSection from './BookStatesSection.svelte';
  import type { BookStatesSectionData, WikiPageData } from './page';
  import type { Tag } from '$lib/types';

  let {
    page,
    href,
    tagHref,
    editHref = null,
    onopenchapter,
    resolveImage,
    familyHref = null,
    atlasHref = null,
    bookStates = null,
    lead,
    aside,
    sections
  }: {
    page: WikiPageData;
    /** URL of an entry's wiki page (slug may be omitted where unknown). */
    href: (id: string, slug?: string) => string;
    tagHref: (tag: Tag) => string;
    /** Where the author edits this entry; null hides the link (e.g. in the published site). */
    editHref?: string | null;
    onopenchapter?: (chapterId: string) => void;
    resolveImage?: (assetId: string) => Promise<{ src: string; alt: string }>;
    /** Where this character's family tree lives (null hides the link). */
    familyHref?: string | null;
    /** URL of the atlas at a map and optionally an item on it (null hides the "Open in atlas" links). */
    atlasHref?: ((mapId: string, itemId?: string) => string) | null;
    /** The "In each book" section, built (and filtered for spoilers) by the host; null hides it. */
    bookStates?: BookStatesSectionData | null;
    lead?: Snippet;
    aside?: Snippet;
    sections?: Snippet;
  } = $props();

  const linkByText = $derived(new Map(page.links.map((l) => [l.target_text, l.target as ResolvedLink | null])));
  const resolveLink = (target: string, entryId: string | null): ResolvedLink | null => {
    if (entryId && page.entries[entryId]) return page.entries[entryId];
    return linkByText.get(normalizeTarget(target)) ?? null;
  };
  const lookup = (id: string) => page.entries[id] ?? null;
</script>

<article class="wiki-entry" aria-labelledby="entry-title">
  <header>
    <p class="kicker">{typeLabel(page.type)}{page.subtype ? ` · ${page.subtype}` : ''}</p>
    <div class="title-row">
      <h1 id="entry-title">{page.name}</h1>
      {#if editHref}<a class="edit" href={editHref}>Edit</a>{/if}
    </div>
    {#if page.aliases.length}<p class="aka">Also known as {page.aliases.join(', ')}</p>{/if}
    <TagList tags={page.tags} href={tagHref} />
  </header>

  {#if page.place}<PlaceBreadcrumb trail={page.place.breadcrumb} {href} />{/if}
  {#if lead}{@render lead()}{/if}

  <div class="cols">
    <div class="main">
      {#if page.summary}<p class="summary">{page.summary}</p>{/if}

      <EntryBody body={page.body} {resolveLink} {href} {resolveImage}
                 label="Wiki text for {page.name}" />

      <Relations relationships={page.relationships} memberships={page.memberships} members={page.members} {href} />

      {#if page.place}<PlaceSections place={page.place} {href} {atlasHref} />{/if}
      {#if page.relatives}<FamilySection relatives={page.relatives} name={page.name} {href} {familyHref} />{/if}
      {#if bookStates}<BookStatesSection section={bookStates} />{/if}
      {#if sections}{@render sections()}{/if}

      <AppearsIn appearances={page.appearances} first={page.firstAppearance} onopen={onopenchapter} />
      <Backlinks backlinks={page.backlinks} {href} />
    </div>

    <div class="side">
      {#if page.image}<figure class="portrait"><img src={page.image.src} alt={page.image.alt} /></figure>{/if}
      <Infobox template={page.template} fields={page.fields} {lookup} {href} />
      {#if page.relatives}<FamilyAside relatives={page.relatives} houses={page.memberships} {href} {familyHref} />{/if}
      {#if aside}{@render aside()}{/if}
    </div>
  </div>
</article>

<style>
  .wiki-entry { display: grid; gap: 1rem; }
  .kicker { margin: 0; font-size: 0.8rem; text-transform: uppercase; letter-spacing: 0.06em; color: var(--muted); }
  .title-row { display: flex; align-items: baseline; gap: 1rem; flex-wrap: wrap; }
  h1 { margin: 0.1rem 0; font-size: 2rem; line-height: 1.15; }
  .edit { font-size: 0.9rem; color: var(--accent); }
  .aka { margin: 0 0 0.5rem; color: var(--muted); font-size: 0.9rem; }
  .cols { display: grid; grid-template-columns: minmax(0, 1fr) 17rem; gap: 2rem; align-items: start; }
  .main { display: grid; gap: 1.5rem; min-width: 0; }
  .side { display: grid; gap: 1rem; }
  .summary { font-size: 1.05rem; margin: 0; max-width: 42rem; }
  .portrait { margin: 0; }
  .portrait img { width: 100%; height: auto; border-radius: calc(var(--radius) * 2); border: 1px solid var(--divider); }
  @media (max-width: 52rem) {
    .cols { grid-template-columns: minmax(0, 1fr); }
    .side { order: -1; }
  }
</style>
