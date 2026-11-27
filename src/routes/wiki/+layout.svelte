<script lang="ts">
  import { goto } from '$app/navigation';
  import { page } from '$app/state';

  let { children } = $props();

  let q = $state('');
  // keep the box in step with the URL (e.g. arriving from a link or the back button)
  $effect(() => { q = page.url.searchParams.get('q') ?? ''; });

  function search(e: SubmitEvent) {
    e.preventDefault();
    const t = q.trim();
    void goto(t ? `/wiki?q=${encodeURIComponent(t)}` : '/wiki');
  }
</script>

<main class="wiki">
  <div class="bar">
    <a class="home" href="/wiki">Wiki</a>
    <form role="search" aria-label="Search the wiki" onsubmit={search}>
      <label for="wiki-q" class="sr">Search entries and chapters</label>
      <input id="wiki-q" type="search" bind:value={q} placeholder="Search entries, aliases and chapters" autocomplete="off" />
      <button type="submit">Search</button>
    </form>
  </div>
  <div class="content">{@render children()}</div>
</main>

<style>
  .wiki { flex: 1; min-width: 0; overflow: auto; }
  .bar { display: flex; gap: 1rem; align-items: center; flex-wrap: wrap; padding: 0.6rem 1.5rem; border-bottom: 1px solid var(--divider); background: var(--surface); position: sticky; top: 0; z-index: 10; }
  .home { font-weight: 700; color: var(--fg); text-decoration: none; }
  form { display: flex; gap: 0.4rem; flex: 1; min-width: 14rem; max-width: 36rem; }
  input { flex: 1; background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.6rem; color: var(--fg); }
  button { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.8rem; cursor: pointer; }
  button:hover { background: var(--hover); }
  .content { padding: 1.25rem 1.5rem 4rem; max-width: 62rem; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
</style>
