/** The single source of truth for app navigation: main areas and the pages inside each. */

export type NavPage = {
  /** Route this page links to, e.g. `/world`. */
  href: string;
  label: string;
  /** One line shown under the label. */
  description: string;
  /** Further routes (SvelteKit patterns, e.g. `/wiki/[slug]`) that belong to this page. */
  covers?: string[];
  /** Not listed in the browser version (the page is there, but only explains that it needs the desktop app). */
  desktopOnly?: boolean;
  /** Listed only while this optional feature is switched on in Settings. */
  feature?: NavFeature;
};

export type NavFeature = 'extensions';

export type NavArea = {
  id: string;
  label: string;
  description: string;
  pages: NavPage[];
};

export const NAV: NavArea[] = [
  {
    id: 'book', label: 'Book', description: 'Reference and health of this book',
    pages: [
      { href: '/home', label: 'Home', description: 'Your books' },
      { href: '/bible', label: 'Bible', description: 'Series rules and notes' },
      { href: '/glossary', label: 'Glossary', description: 'Terms and spellings' },
      { href: '/progress', label: 'Progress', description: 'Goals and word counts' },
      { href: '/audit', label: 'Audit', description: 'Problems to review' }
    ]
  },
  {
    id: 'write', label: 'Write', description: 'Draft and revise chapters',
    pages: [
      { href: '/write', label: 'Write', description: 'Chapters and editor' },
      { href: '/chapters', label: 'Chapters', description: 'Every chapter at a glance' },
      { href: '/read', label: 'Read', description: 'Read the book as a reader would' },
      { href: '/import', label: 'Import', description: 'Bring in .docx, .odt or .md' }
    ]
  },
  {
    id: 'world', label: 'World', description: 'Everything the story knows',
    pages: [
      { href: '/world', label: 'Entries', description: 'Characters, places, things', covers: ['/world/templates'] },
      { href: '/wiki', label: 'Wiki', description: 'Linked reading view', covers: ['/wiki/[slug]'] },
      { href: '/graph', label: 'Graph', description: 'Relationship web' },
      { href: '/family', label: 'Family', description: 'Trees and lineages' },
      { href: '/atlas', label: 'Atlas', description: 'Maps and pins' },
      { href: '/timeline', label: 'Timeline', description: 'Events and calendars' },
      { href: '/boards', label: 'Boards', description: 'Plot and mood boards' },
      { href: '/lens', label: 'Story lens', description: 'Who knows what' }
    ]
  },
  {
    id: 'publish', label: 'Publish', description: 'Send it out',
    pages: [
      { href: '/export', label: 'Export', description: 'Word, ODT, EPUB, print PDF' },
      { href: '/export/style', label: 'Book style', description: 'Fonts, trim size, layout' },
      { href: '/export/wiki', label: 'Wiki site', description: 'Spoiler-aware static wiki' }
    ]
  },
  {
    id: 'system', label: 'System', description: 'App and data',
    pages: [
      { href: '/backup', label: 'Backup', description: 'Snapshots and restore' },
      { href: '/transfer', label: 'Move between computers', description: 'Export and import worlds, series and books' },
      { href: '/local-ai', label: 'Local AI', description: 'Run AI on this computer', desktopOnly: true },
      { href: '/extensions', label: 'Extensions', description: 'Add features, choose what they may do', covers: ['/extensions/view'], desktopOnly: true, feature: 'extensions' },
      { href: '/themes', label: 'Themes', description: 'Colours and fonts for the app' }
    ]
  }
];

/** The navigation for the running app: the browser version drops pages that only exist on the desktop. */
export function navFor(desktop: boolean, nav: NavArea[] = NAV, features: ReadonlySet<NavFeature> = new Set()): NavArea[] {
  const shown = (p: NavPage) => (desktop || !p.desktopOnly) && (!p.feature || features.has(p.feature));
  return nav.map((a) => ({ ...a, pages: a.pages.filter(shown) })).filter((a) => a.pages.length > 0);
}

/** Routes deliberately outside the navigation (they render without app chrome). */
export const CHROMELESS_ROUTES = ['/print'];

/** Every route pattern the config claims, with the page that claims it. */
export function claimedRoutes(nav: NavArea[] = NAV): { route: string; area: string; page: string }[] {
  return nav.flatMap((a) =>
    a.pages.flatMap((p) => [p.href, ...(p.covers ?? [])].map((route) => ({ route, area: a.id, page: p.href })))
  );
}

/** The static part of a route pattern: `/wiki/[slug]` becomes `/wiki`. */
const prefixOf = (route: string) => route.split('/[')[0] || '/';
const within = (path: string, prefix: string) => path === prefix || path.startsWith(prefix + '/');

/** Area id to the `href` of the page last visited in it. */
export type LastPages = Record<string, string>;

/** The setting key the map is stored under (JSON). */
export const LAST_PAGES_SETTING = 'nav_last_pages';

/**
 * Reads the stored map. Anything unreadable, and any entry whose area or page is not in the config (a page that
 * was renamed or removed since), is dropped, so a stale value can never send the user to a dead route.
 */
export function parseLastPages(raw: string | null | undefined, nav: NavArea[] = NAV): LastPages {
  let value: unknown;
  try { value = raw ? JSON.parse(raw) : null; } catch { return {}; }
  if (!value || typeof value !== 'object' || Array.isArray(value)) return {};
  const out: LastPages = {};
  for (const area of nav) {
    const href = (value as Record<string, unknown>)[area.id];
    if (typeof href === 'string' && area.pages.some((p) => p.href === href)) out[area.id] = href;
  }
  return out;
}

/** The map after visiting `pathname`: unchanged (same object) when the path is outside the nav or already remembered. */
export function withVisit(last: LastPages, pathname: string, nav: NavArea[] = NAV): LastPages {
  const here = locate(pathname, nav);
  if (!here || last[here.area.id] === here.page.href) return last;
  return { ...last, [here.area.id]: here.page.href };
}

/** Where clicking an area's tab goes: its last visited page if that is still in the config, else its first page. */
export function areaTarget(areaId: string, last: LastPages, nav: NavArea[] = NAV): string | null {
  const area = nav.find((a) => a.id === areaId);
  if (!area || area.pages.length === 0) return null;
  const href = last[areaId];
  return href && area.pages.some((p) => p.href === href) ? href : area.pages[0].href;
}

/** The area and page a pathname belongs to (longest matching route wins), or null. */
export function locate(pathname: string, nav: NavArea[] = NAV): { area: NavArea; page: NavPage } | null {
  let best: { area: NavArea; page: NavPage; len: number } | null = null;
  for (const area of nav) {
    for (const page of area.pages) {
      for (const route of [page.href, ...(page.covers ?? [])]) {
        const prefix = prefixOf(route);
        if (within(pathname, prefix) && (!best || prefix.length > best.len)) best = { area, page, len: prefix.length };
      }
    }
  }
  return best && { area: best.area, page: best.page };
}
