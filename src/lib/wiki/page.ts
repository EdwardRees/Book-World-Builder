import type {
  Appearance, Backlink, CharacterMembership, CharacterRelatives, EntryLinkRow, EntryRelationship, EntryType,
  GroupMember, Tag
} from '$lib/types';
import type { EntryTemplate } from '$lib/templates';
import type { ResolvedLink } from './links';

/**
 * Everything an entry's wiki page shows, as plain data. The app route loads it through the data adapter; the
 * V2 static export will fill the same shape from its snapshot bundle.
 */
export interface WikiPageData {
  id: string;
  name: string;
  type: EntryType;
  subtype: string | null;
  summary: string | null;
  /** Names other than the entry's own (nicknames, titles...). */
  aliases: string[];
  fields: Record<string, unknown>;
  /** TipTap JSON, serialized. */
  body: string;
  template: EntryTemplate | null;
  image: { src: string; alt: string } | null;
  tags: Tag[];
  /** The body's links with what each resolves to. */
  links: EntryLinkRow[];
  backlinks: Backlink[];
  appearances: Appearance[];
  firstAppearance: Appearance | null;
  relationships: EntryRelationship[];
  memberships: CharacterMembership[];
  members: GroupMember[];
  /** Entries that link-typed infobox fields may point at, by id. */
  entries: Record<string, ResolvedLink>;
  /** Characters only: computed family (step 14). */
  relatives?: CharacterRelatives | null;
}
