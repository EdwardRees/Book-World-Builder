<script lang="ts">
  import '../app.css';
  import { onMount, untrack } from 'svelte';
  import { page } from '$app/state';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { settings } from '$lib/stores/settings.svelte';
  import { bookStyle } from '$lib/stores/bookStyle.svelte';
  import { themeStore } from '$lib/stores/theme.svelte';
  import ThemePicker from '$lib/components/ThemePicker.svelte';
  import SettingsMenu from '$lib/components/SettingsMenu.svelte';
  import BookSwitcher from '$lib/components/BookSwitcher.svelte';

  let { children } = $props();

  // The book style follows the active book (switching books, or opening a chapter of another book).
  $effect(() => {
    const id = manuscript.book?.book_id;
    untrack(() => void bookStyle.load(id));
  });

  onMount(() => {
    themeStore.applyCached();
    void themeStore.load();
    void settings.load();
    void manuscript.init();
    const onHide = () => void manuscript.flush();
    window.addEventListener('beforeunload', onHide);
    window.addEventListener('blur', onHide);
    return () => { window.removeEventListener('beforeunload', onHide); window.removeEventListener('blur', onHide); };
  });
</script>

{#if page.url.pathname.startsWith('/print')}
  {@render children()}
{:else}
<div class="app">
  <header>
    <BookSwitcher books={manuscript.books} activeId={manuscript.book?.book_id ?? null}
                  fallbackTitle={manuscript.book?.title ?? 'WorldForge'} onselect={(id) => void manuscript.switchBook(id)} />
    <nav aria-label="Main"><a href="/home" aria-current={page.url.pathname.startsWith('/home') ? 'page' : undefined}>Home</a>
      <a href="/write" aria-current={page.url.pathname.startsWith('/write') ? 'page' : undefined}>Write</a>
      <a href="/read" aria-current={page.url.pathname.startsWith('/read') ? 'page' : undefined}>Read</a>
      <a href="/world" aria-current={page.url.pathname.startsWith('/world') ? 'page' : undefined}>World</a>
      <a href="/wiki" aria-current={page.url.pathname.startsWith('/wiki') ? 'page' : undefined}>Wiki</a>
      <a href="/atlas" aria-current={page.url.pathname.startsWith('/atlas') ? 'page' : undefined}>Atlas</a>
      <a href="/boards" aria-current={page.url.pathname.startsWith('/boards') ? 'page' : undefined}>Boards</a>
      <a href="/timeline" aria-current={page.url.pathname.startsWith('/timeline') ? 'page' : undefined}>Timeline</a>
      <a href="/glossary" aria-current={page.url.pathname.startsWith('/glossary') ? 'page' : undefined}>Glossary</a>
      <a href="/bible" aria-current={page.url.pathname.startsWith('/bible') ? 'page' : undefined}>Bible</a>
      <a href="/lens" aria-current={page.url.pathname.startsWith('/lens') ? 'page' : undefined}>Lens</a>
      <a href="/graph" aria-current={page.url.pathname.startsWith('/graph') ? 'page' : undefined}>Graph</a>
      <a href="/family" aria-current={page.url.pathname.startsWith('/family') ? 'page' : undefined}>Family</a>
      <a href="/audit" aria-current={page.url.pathname.startsWith('/audit') ? 'page' : undefined}>Audit</a>
      <a href="/progress" aria-current={page.url.pathname.startsWith('/progress') ? 'page' : undefined}>Progress</a>
      <a href="/import" aria-current={page.url.pathname.startsWith('/import') ? 'page' : undefined}>Import</a>
      <a href="/export" aria-current={page.url.pathname.startsWith('/export') ? 'page' : undefined}>Export</a>
      <a href="/backup" aria-current={page.url.pathname.startsWith('/backup') ? 'page' : undefined}>Backup</a></nav>
    <span class="grow"></span>
    <span class="status" aria-live="polite">
      {manuscript.saveState === 'saved' ? 'Saved' : manuscript.saveState === 'error' ? 'Save failed' : 'Saving…'}
    </span>
    <ThemePicker />
    <SettingsMenu />
  </header>
  {#if manuscript.error}<div class="err" role="alert">{manuscript.error}</div>{/if}
  <div class="body">{@render children()}</div>
</div>
{/if}

<style>
  .app { display: flex; flex-direction: column; height: 100vh; }
  header { display: flex; align-items: center; gap: 1rem; padding: 0.5rem 1rem; border-bottom: 1px solid var(--border); background: var(--surface); }
  nav a { color: var(--fg); text-decoration: none; padding: 0.25rem 0.5rem; border-radius: 4px; }
  nav a[aria-current] { background: var(--accent-soft); }
  .grow { flex: 1; }
  .status { font-size: 0.8rem; color: var(--muted); }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; }
  .body { flex: 1; min-height: 0; display: flex; }
</style>
