import { data } from '$lib/data';
import { buildProtectedTerms } from '$lib/autocorrect';

/**
 * Terms autocorrect must never alter: protected glossary terms plus every entry name and alias.
 * Read by the editor's typography rules through a getter, so a refresh takes effect immediately.
 */
class Dictionary {
  protectedTerms = $state.raw<string[]>([]);

  async refresh(worldId: string | null | undefined) {
    if (!worldId) return;
    try {
      const [glossary, aliases] = await Promise.all([data.listGlossary(worldId), data.listWorldAliases(worldId)]);
      this.protectedTerms = buildProtectedTerms({ glossary, aliases });
    } catch {
      /* keep the previous list */
    }
  }
}

export const dictionary = new Dictionary();
