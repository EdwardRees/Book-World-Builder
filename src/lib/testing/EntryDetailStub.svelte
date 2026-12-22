<script lang="ts">
  import type { EntrySummary } from '$lib/types';
  let { entryId, allEntries }: { entryId: string; allEntries: EntrySummary[]; onchanged: () => void; ondeleted: () => void } = $props();
</script>
<div data-testid="entry-detail" data-entry-id={entryId}>{allEntries.length} entries</div>
