import { data } from '$lib/data';
import { parseReadMode, type ReadMode } from '$lib/readerPages';
import { parseLayout, parsePovFilter, parseStatusFilter, type PovFilter, type StatusFilter } from '$lib/chapterDashboard';
import { parseHomeView, type HomeView } from '$lib/bookshelf';
import { LAST_PAGES_SETTING, parseLastPages, withVisit, type LastPages } from '$lib/nav';

/** App settings kept in the `settings` table (IDEA.md section 7). Booleans are stored as 'true' / 'false'. */
class Settings {
  /** Tab indents (and Shift-Tab outdents) in the editors. Off: Tab always moves focus. */
  tabIndent = $state(true);
  /** Dictionary spell-check in the editors. */
  spellcheck = $state(true);
  /** The navigation page-list column is hidden (tab strip only). */
  navCollapsed = $state(false);
  /** The page last visited in each navigation area (area id to page href). */
  lastPages = $state<LastPages>({});
  /** The Read page layout: both views show the chapter as single pages; 'book' hides the highlights and the details panel, 'reference' shows them. */
  readMode = $state<ReadMode>('book');
  /** Chapters dashboard: cards or list layout, and the remembered status / POV filters. */
  chaptersLayout = $state<'cards' | 'list'>('cards');
  chaptersStatus = $state<StatusFilter>('all');
  chaptersPov = $state<PovFilter>('all');
  /** Home page: the bookshelf or the manage list. */
  homeView = $state<HomeView>('shelf');
  /** The one-time "click an underlined word" hint has been shown. */
  spellHintSeen = $state(false);
  /** Desktop only: extensions are switched on (off by default; while off, no extension code runs and the page is hidden). */
  extensions = $state(false);
  loaded = $state(false);

  async load() {
    try {
      const all = await data.listSettings();
      this.lastPages = parseLastPages(all[LAST_PAGES_SETTING]);
      this.tabIndent = all.tab_indent !== 'false';
      this.spellcheck = all.spellcheck !== 'false';
      this.spellHintSeen = all.spell_hint_seen === 'true';
      this.navCollapsed = all.nav_collapsed === 'true';
      this.readMode = parseReadMode(all.read_mode);
      this.chaptersLayout = parseLayout(all.chapters_layout);
      this.chaptersStatus = parseStatusFilter(all.chapters_status);
      this.chaptersPov = parsePovFilter(all.chapters_pov);
      this.homeView = parseHomeView(all.home_view);
      this.extensions = __WF_DESKTOP__ && all.extensions_enabled === 'true';
    } catch {
      /* defaults stay */
    }
    this.loaded = true;
  }

  async setTabIndent(v: boolean) {
    this.tabIndent = v;
    await data.setSetting('tab_indent', String(v));
  }

  async setNavCollapsed(v: boolean) {
    this.navCollapsed = v;
    try { await data.setSetting('nav_collapsed', String(v)); } catch { /* keep the in-memory value */ }
  }

  async setReadMode(m: ReadMode) {
    this.readMode = m;
    try { await data.setSetting('read_mode', m); } catch { /* keep the in-memory value */ }
  }

  async setHomeView(v: HomeView) {
    this.homeView = v;
    try { await data.setSetting('home_view', v); } catch { /* keep the in-memory value */ }
  }

  async setChaptersLayout(v: 'cards' | 'list') {
    this.chaptersLayout = v;
    try { await data.setSetting('chapters_layout', v); } catch { /* keep the in-memory value */ }
  }

  async setChaptersStatus(v: StatusFilter) {
    this.chaptersStatus = v;
    try { await data.setSetting('chapters_status', v); } catch { /* keep the in-memory value */ }
  }

  async setChaptersPov(v: PovFilter) {
    this.chaptersPov = v;
    try { await data.setSetting('chapters_pov', v); } catch { /* keep the in-memory value */ }
  }

  /** Remembers `pathname` as the last page of its area (ignored outside the nav, or when unchanged). */
  async visit(pathname: string) {
    const next = withVisit(this.lastPages, pathname);
    if (next === this.lastPages) return;
    this.lastPages = next;
    try { await data.setSetting(LAST_PAGES_SETTING, JSON.stringify(next)); } catch { /* keep the in-memory value */ }
  }

  async markSpellHintSeen() {
    this.spellHintSeen = true;
    try { await data.setSetting('spell_hint_seen', 'true'); } catch { /* keep the in-memory value */ }
  }

  async setExtensions(v: boolean) {
    this.extensions = v;
    await data.setSetting('extensions_enabled', String(v));
  }

  async setSpellcheck(v: boolean) {
    this.spellcheck = v;
    await data.setSetting('spellcheck', String(v));
  }
}

export const settings = new Settings();
