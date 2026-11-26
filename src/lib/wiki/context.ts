import type { ResolvedLink } from './links';

/** What the body renderer needs from its host. Plain data and callbacks: no stores, no data adapter. */
export interface BodyContext {
  /** What `[[target]]` points at (null = broken link). `entryId` is the hint stored on the link node, if any. */
  resolveLink: (target: string, entryId: string | null) => ResolvedLink | null;
  /** URL of an entry's wiki page. */
  href: (id: string, slug: string) => string;
  /** Display source and alt text for an image asset; omit to show images as a labelled placeholder. */
  resolveImage?: (assetId: string) => Promise<{ src: string; alt: string }>;
  /** A link was hovered or focused (link and its element), or left (null). */
  onpreview: (link: ResolvedLink | null, el: HTMLElement | null, uid: string) => void;
  /** The id of the preview card describing the link with this uid, while it is showing. */
  describedBy: (uid: string) => string | undefined;
}
