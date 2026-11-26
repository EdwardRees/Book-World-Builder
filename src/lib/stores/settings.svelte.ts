import { data } from '$lib/data';

/** App settings kept in the `settings` table (IDEA.md section 7). Booleans are stored as 'true' / 'false'. */
class Settings {
  /** Tab indents (and Shift-Tab outdents) in the editors. Off: Tab always moves focus. */
  tabIndent = $state(true);
  /** Dictionary spell-check in the editors. */
  spellcheck = $state(true);
  loaded = $state(false);

  async load() {
    try {
      const all = await data.listSettings();
      this.tabIndent = all.tab_indent !== 'false';
      this.spellcheck = all.spellcheck !== 'false';
    } catch {
      /* defaults stay */
    }
    this.loaded = true;
  }

  async setTabIndent(v: boolean) {
    this.tabIndent = v;
    await data.setSetting('tab_indent', String(v));
  }

  async setSpellcheck(v: boolean) {
    this.spellcheck = v;
    await data.setSetting('spellcheck', String(v));
  }
}

export const settings = new Settings();
