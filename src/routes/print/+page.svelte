<script lang="ts">
  // The separate "print" window: it shows only the print document (the app's header and styles are not part of it),
  // so the system print dialog prints the book and nothing else. The request is placed by the Rust command that
  // opened the window. Opening this URL directly shows a hint.
  import { onMount } from 'svelte';
  import { data } from '$lib/data';
  import { mountPrintDocument } from '$lib/printPreview';
  import type { PrintOptions } from '$lib/types';

  type Req = PrintOptions & { book_id: string };
  let message = $state('Preparing the print document…');

  onMount(() => {
    const req = (window as unknown as { __PRINT_REQUEST__?: Req }).__PRINT_REQUEST__;
    if (!req) {
      message = 'Nothing to print. Open this from Export > Print / PDF.';
      return;
    }
    void (async () => {
      try {
        const doc = await data.printDocument(req.book_id, { chapter_ids: req.chapter_ids, toc: req.toc, page_numbers: req.page_numbers });
        const print = () => void data.printWindow().catch(() => {});
        mountPrintDocument(window, doc.html, print);
        // Let images decode, then open the dialog once. The toolbar button opens it again.
        setTimeout(print, 400);
      } catch (e) {
        message = `Could not prepare the print document: ${String(e)}`;
      }
    })();
  });
</script>

<main><p role="status">{message}</p></main>

<style>
  main { padding: 2rem; }
</style>
