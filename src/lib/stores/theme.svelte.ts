import { data } from '$lib/data';
import { BUILTIN_THEMES, DEFAULT_THEME_ID, applyTheme, resolveTheme, type ThemeDef } from '$lib/themes';

const CACHE_KEY = 'theme'; // only to avoid a flash on first paint; the settings table is the source of truth

/** App themes: built-ins plus JSON files from the themes folder. The active id lives in settings ('theme'). */
class ThemeStore {
  all = $state<ThemeDef[]>(BUILTIN_THEMES);
  activeId = $state(DEFAULT_THEME_ID);
  warnings = $state<string[]>([]);
  dir = $state('');
  error = $state<string | null>(null);

  /** Ids of the themes that ship with the app (they cannot be changed or deleted). */
  readonly builtinIds = new Set(BUILTIN_THEMES.map((t) => t.id));

  #apply() {
    applyTheme(document.documentElement, resolveTheme(this.all, this.activeId));
  }

  /** Synchronous first paint from the last-used built-in theme (user themes wait for load()). */
  applyCached() {
    try {
      const id = localStorage.getItem(CACHE_KEY);
      if (id && BUILTIN_THEMES.some((t) => t.id === id)) {
        this.activeId = id;
        this.#apply();
      }
    } catch { /* no storage */ }
  }

  async load() {
    try {
      const list = await data.listThemes();
      this.warnings = list.warnings;
      this.dir = list.dir;
      this.all = [...BUILTIN_THEMES, ...list.themes];
    } catch (e) {
      this.warnings = [`Could not load user themes: ${e}`];
    }
    try {
      this.activeId = (await data.getSetting('theme')) ?? this.activeId;
    } catch { /* keep the cached/default one */ }
    this.#apply();
    this.#cache();
  }

  async select(id: string) {
    this.activeId = id;
    this.#apply();
    this.#cache();
    try {
      await data.setSetting('theme', id);
    } catch (e) {
      this.error = String(e);
    }
  }

  async openFolder() {
    this.error = null;
    try {
      await data.openThemesFolder();
    } catch (e) {
      this.error = String(e);
    }
  }

  #cache() {
    try { localStorage.setItem(CACHE_KEY, resolveTheme(this.all, this.activeId).id); } catch { /* no storage */ }
  }
}

export const themeStore = new ThemeStore();
