import { data } from '$lib/data';
import type { BookStyle, SceneBreakStyle } from '$lib/types';

export interface SceneBreakDefault { style: SceneBreakStyle; assetId: string | null }

/** Book-level style config (book_styles.config): how the finished book looks. Separate from app themes. */
class BookStyleStore {
  config = $state<BookStyle>({});
  #bookId: string | null = null;

  /** The book's default scene break; '***' until set. */
  sceneBreak = $derived.by<SceneBreakDefault>(() => {
    const sb = this.config.scene_break;
    const style = sb?.style === 'fleuron' || sb?.style === 'asset' ? sb.style : '***';
    return { style, assetId: style === 'asset' ? (sb?.asset_id ?? null) : null };
  });

  /** Words-per-page override for page estimates, if the author set one. */
  wordsPerPage = $derived.by<number | null>(() => {
    const n = this.config.words_per_page;
    return typeof n === 'number' && n > 0 ? n : null;
  });

  async load(bookId: string | null | undefined) {
    if (!bookId) return;
    this.#bookId = bookId;
    try {
      this.config = await data.getBookStyle(bookId);
    } catch {
      /* defaults stay */
    }
  }

  async #patch(patch: Record<string, unknown>) {
    if (!this.#bookId) throw new Error('book not loaded');
    this.config = await data.updateBookStyle(this.#bookId, patch);
  }

  setSceneBreak(style: SceneBreakStyle, assetId: string | null = null) {
    return this.#patch({ scene_break: { style, asset_id: style === 'asset' ? assetId : null } });
  }

  /** null clears the override. */
  setWordsPerPage(n: number | null) {
    return this.#patch({ words_per_page: n });
  }
}

export const bookStyle = new BookStyleStore();
