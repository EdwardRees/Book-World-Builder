import { data } from '$lib/data';
import type { BookStyle, ParaFormat, SceneBreakStyle } from '$lib/types';
import { cleanSize } from '$lib/ornament';
import { paraDefaultsVars } from '$lib/editor/extensions/paragraphFormat';

export interface SceneBreakDefault { style: SceneBreakStyle; assetId: string | null; size: number | null }

/** Book-level style config (book_styles.config): how the finished book looks. Separate from app themes. */
class BookStyleStore {
  config = $state<BookStyle>({});
  /** The book's paragraph default (layout settings `body.para_defaults`, usually from an import); null when unset. */
  paraDefaults = $state<ParaFormat | null>(null);
  /** `paraDefaults` as CSS variables for the chapter editor; '' when unset. */
  paraDefaultsCss = $derived(paraDefaultsVars(this.paraDefaults));
  #bookId: string | null = null;

  /** The book's default scene break; '***' until set. */
  sceneBreak = $derived.by<SceneBreakDefault>(() => {
    const sb = this.config.scene_break;
    const style = sb?.style === 'fleuron' || sb?.style === 'asset' ? sb.style : '***';
    return { style, assetId: style === 'asset' ? (sb?.asset_id ?? null) : null, size: cleanSize(sb?.size) };
  });

  /** Words-per-page override for page estimates, if the author set one. */
  wordsPerPage = $derived.by<number | null>(() => {
    const n = this.config.words_per_page;
    return typeof n === 'number' && n > 0 ? n : null;
  });

  async load(bookId: string | null | undefined) {
    if (!bookId) return;
    this.#bookId = bookId;
    this.paraDefaults = null;
    await Promise.all([
      data.getBookStyle(bookId).then((c) => { this.config = c; }).catch(() => { /* defaults stay */ }),
      this.reloadParaDefaults()
    ]);
  }

  /** Refetches the paragraph default (call after something, such as an import, changes it). Failures leave it as it was. */
  async reloadParaDefaults() {
    const bookId = this.#bookId;
    if (!bookId) return;
    try {
      const { settings } = await data.getBookLayout(bookId);
      if (this.#bookId === bookId) this.paraDefaults = settings.body.para_defaults ?? null;
    } catch {
      /* the app look stays */
    }
  }

  async #patch(patch: Record<string, unknown>) {
    if (!this.#bookId) throw new Error('book not loaded');
    this.config = await data.updateBookStyle(this.#bookId, patch);
  }

  setSceneBreak(style: SceneBreakStyle, assetId: string | null = null) {
    return this.#patch({ scene_break: this.#sceneBreakPatch(style, style === 'asset' ? assetId : null, this.sceneBreak.size) });
  }

  /** The default image size (percent of the text width, 10 to 100); null removes it. */
  setSceneBreakSize(size: number | null) {
    const { style, assetId } = this.sceneBreak;
    return this.#patch({ scene_break: this.#sceneBreakPatch(style, assetId, size) });
  }

  /** `update_book_style` replaces `scene_break` as a whole, so every field is carried; a null size is left out. */
  #sceneBreakPatch(style: SceneBreakStyle, assetId: string | null, size: number | null) {
    return { style, asset_id: assetId, ...(size === null ? {} : { size }) };
  }

  /** null clears the override. */
  setWordsPerPage(n: number | null) {
    return this.#patch({ words_per_page: n });
  }
}

export const bookStyle = new BookStyleStore();
