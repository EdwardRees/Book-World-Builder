/** The single source of truth for app navigation: main areas and the pages inside each. */

export type NavPage = {
  /** Route this page links to, e.g. `/world`. */
  href: string;
  label: string;
  /** One line shown under the label. */
  description: string;
  /** Further routes (SvelteKit patterns, e.g. `/wiki/[slug]`) that belong to this page. */
  covers?: string[];
};

export type NavArea = {
  id: string;
  label: string;
  description: string;
  pages: NavPage[];
};

export const NAV: NavArea[] = [
  {
    id: 'write', label: 'Write', description: 'Draft and revise chapters',
    pages: [
      { href: '/write', label: 'Write', description: 'Chapters and editor' },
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
      { href: '/themes', label: 'Themes', description: 'Colours and fonts for the app' }
    ]
  }
];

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
