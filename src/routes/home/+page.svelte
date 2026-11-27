<script lang="ts">
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { data } from '$lib/data';
  import { movedOrder } from '$lib/books';
  import BookManager from '$lib/components/BookManager.svelte';

  // Counts change as you write, so reload them whenever this screen opens.
  onMount(async () => {
    try {
      await manuscript.flush();
      await manuscript.refreshBooks();
    } catch (e) {
      manuscript.error = String(e);
    }
  });

  async function open(bookId: string) {
    await manuscript.switchBook(bookId);
    await goto('/write');
  }
  async function create(title: string, subtitle: string | null, author: string | null) {
    const b = await manuscript.createBook(title, subtitle, author);
    if (b) await manuscript.switchBook(b.book_id);
  }
  async function move(bookId: string, dir: -1 | 1) {
    const ids = manuscript.books.map((b) => b.book_id);
    const next = movedOrder(ids, ids.indexOf(bookId), dir);
    if (next) await manuscript.reorderBooks(next);
  }
</script>

<main>
  <h1>{manuscript.book ? 'Your world' : 'Loading…'}</h1>
  <p class="lead">Every book in this world, in story order. The active book is the one Write, Read, Import, Export and Progress work on; switch it here or from the header.</p>
  <BookManager
    books={manuscript.books}
    activeId={manuscript.book?.book_id ?? null}
    onopen={open}
    oncreate={create}
    onupdate={(id, u) => manuscript.updateAnyBook(id, u)}
    onmove={move}
    ondelete={async (id) => void (await manuscript.deleteBook(id))}
    onimpact={(id) => data.bookDeleteImpact(id)} />
</main>

<style>
  main { flex: 1; overflow: auto; padding: 1.5rem 2rem; max-width: 70rem; }
  h1 { margin-top: 0; }
  .lead { color: var(--muted); max-width: 45rem; }
</style>
