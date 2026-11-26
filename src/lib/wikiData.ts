import { data } from '$lib/data';
import { assetUrl } from '$lib/assets';
import { resolveTemplate } from '$lib/templates';
import type { WikiPageData } from '$lib/wiki/page';
import type { ResolvedLink } from '$lib/wiki/links';
import type { CharacterMembership, EntryRelationship, GroupMember } from '$lib/types';
import type { PlacePageData } from '$lib/wiki/page';

/**
 * Loads everything an entry's wiki page shows through the data adapter and shapes it as plain data for the
 * pure components in `$lib/wiki`. This is the only place the wiki touches the adapter.
 */
export async function loadWikiPage(entryId: string): Promise<WikiPageData> {
  const entry = await data.getEntry(entryId);
  const isGroup = entry.type === 'faction' || entry.type === 'family';
  const [links, backlinks, appearances, firstAppearance, tags, relationships, custom, all, memberships, members, image] =
    await Promise.all([
      data.entryLinks(entryId),
      data.entryBacklinks(entryId),
      data.entryAppearances(entryId),
      data.firstAppearance(entryId),
      data.entryTags(entryId),
      data.listEntryRelationships(entryId),
      data.listTemplates(entry.world_id),
      data.listEntries(entry.world_id),
      entry.type === 'character' ? data.listCharacterMemberships(entryId) : Promise.resolve([] as CharacterMembership[]),
      isGroup ? data.listGroupMembers(entryId) : Promise.resolve([] as GroupMember[]),
      loadImage(entry.profile_asset_id)
    ]);
  const [relatives, place] = await Promise.all([
    entry.type === 'character' ? data.characterRelatives(entryId) : Promise.resolve(null),
    entry.type === 'place' ? loadPlace(entryId) : Promise.resolve(null)
  ]);
  const entries: Record<string, ResolvedLink> = {};
  for (const e of all) entries[e.id] = { id: e.id, name: e.name, slug: e.slug, type: e.type, summary: e.summary };
  return {
    id: entry.id,
    name: entry.name,
    type: entry.type,
    subtype: entry.subtype,
    summary: entry.summary,
    aliases: entry.aliases.filter((a) => a.kind !== 'primary').map((a) => a.alias),
    fields: entry.fields,
    body: entry.body,
    template: resolveTemplate(entry.template_ref, entry.type, entry.subtype, custom),
    image,
    tags,
    links,
    backlinks,
    appearances,
    firstAppearance,
    relationships: relationships as EntryRelationship[],
    memberships,
    members,
    entries,
    relatives,
    place
  };
}

async function loadPlace(entryId: string): Promise<PlacePageData> {
  const [breadcrumb, children, connections, maps] = await Promise.all([
    data.placeBreadcrumb(entryId),
    data.placeChildren(entryId),
    data.placeConnections(entryId),
    data.mapsForEntry(entryId)
  ]);
  return { breadcrumb, children, residents: connections.residents, rulers: connections.rulers, basedHere: connections.based_here, maps };
}

async function loadImage(assetId: string | null): Promise<{ src: string; alt: string } | null> {
  if (!assetId) return null;
  try {
    const [asset, src] = await Promise.all([data.getAsset(assetId), assetUrl(assetId)]);
    return { src, alt: asset.alt_text };
  } catch {
    return null;
  }
}

/** Image resolver for images inside an entry body. */
export async function resolveBodyImage(assetId: string): Promise<{ src: string; alt: string }> {
  const [asset, src] = await Promise.all([data.getAsset(assetId), assetUrl(assetId)]);
  return { src, alt: asset.alt_text };
}
