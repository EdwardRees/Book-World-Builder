<script lang="ts">
  /** Test-only wrapper that lets a test change the `covers` prop after mount. */
  import BookShelf from '$lib/components/BookShelf.svelte';
  import type { ShelfItem } from '$lib/bookshelf';
  let { items, covers: initial }: { items: ShelfItem[]; covers: Record<string, { assetId: string; url: string | null; alt: string }> } = $props();
  // svelte-ignore state_referenced_locally
  let covers = $state(initial);
  export function setCovers(c: typeof covers) { covers = c; }
</script>
<BookShelf {items} activeId={null} {covers} onopen={() => {}} oncreate={() => {}} worldHref="/world" />
