import type {
  Appearance, Backlink, CharacterMembership, CharacterRelatives, EntryLinkRow, EntryMaps, EntryRelationship, EntryType,
  BookState, GroupMember, PlaceChild, PlaceConnections, PlaceRef, Tag
} from '$lib/types';
import type { EntryTemplate } from '$lib/templates';
import type { ResolvedLink } from './links';

/** What a place's page adds to the common sections (step 15). */
export interface PlacePageData {
  /** Outermost container first, the place itself last. */
  breadcrumb: PlaceRef[];
  /** The places directly inside it. */
  children: PlaceChild[];
  residents: PlaceConnections['residents'];
  rulers: PlaceConnections['rulers'];
  basedHere: PlaceConnections['based_here'];
  /** Maps attached to the place, and pins/regions/paths linked to it, each with a position. */
  maps: EntryMaps;
}

/** The "In each book" section: already filtered by the host (the pure component only draws it). */
export interface BookStatesSectionData {
  items: BookState[];
  showNotes: boolean;
  includeLater: boolean;
  /** States hidden only because notes are switched off. */
  hiddenNow: number;
  /** States in books after the active one that are left out. */
  laterCount: number;
  /** Why notes start hidden (a reveal risk), or null. */
  reason: string | null;
  ontogglenotes: (on: boolean) => void;
  ontogglelater: (on: boolean) => void;
}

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
  /** Places only (step 15). */
  place?: PlacePageData | null;
}
