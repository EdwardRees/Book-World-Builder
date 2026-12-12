<script lang="ts">
  let { onclose }: { entryId: string; currentChapterId: string | null; onclose: () => void; onopenchapter: (id: string) => void } = $props();
</script>
<button type="button" data-testid="panel-close" onclick={onclose}>Close</button>
