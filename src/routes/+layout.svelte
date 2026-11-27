<script lang="ts">
  import '../app.css';
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { settings } from '$lib/stores/settings.svelte';
  import { bookStyle } from '$lib/stores/bookStyle.svelte';
  import { themeStore } from '$lib/stores/theme.svelte';
  import ThemePicker from '$lib/components/ThemePicker.svelte';
  import SettingsMenu from '$lib/components/SettingsMenu.svelte';

  let { children } = $props();

  onMount(() => {
    themeStore.applyCached();
    void themeStore.load();
    void settings.load();
    void manuscript.init().then(() => bookStyle.load(manuscript.book?.book_id));
    const onHide = () => void manuscript.flush();
    window.addEventListener('beforeunload', onHide);
    window.addEventListener('blur', onHide);
    return () => { window.removeEventListener('beforeunload', onHide); window.removeEventListener('blur', onHide); };
  });
</script>

<div class="app">
  <header>
    <strong>{manuscript.book?.title ?? 'WorldForge'}</strong>
    <nav aria-label="Main"><a href="/write" aria-current={page.url.pathname.startsWith('/write') ? 'page' : undefined}>Write</a>
      <a href="/read" aria-current={page.url.pathname.startsWith('/read') ? 'page' : undefined}>Read</a>
      <a href="/world" aria-current={page.url.pathname.startsWith('/world') ? 'page' : undefined}>World</a>
      <a href="/wiki" aria-current={page.url.pathname.startsWith('/wiki') ? 'page' : undefined}>Wiki</a>
      <a href="/atlas" aria-current={page.url.pathname.startsWith('/atlas') ? 'page' : undefined}>Atlas</a>
      <a href="/boards" aria-current={page.url.pathname.startsWith('/boards') ? 'page' : undefined}>Boards</a>
      <a href="/timeline" aria-current={page.url.pathname.startsWith('/timeline') ? 'page' : undefined}>Timeline</a>
      <a href="/glossary" aria-current={page.url.pathname.startsWith('/glossary') ? 'page' : undefined}>Glossary</a>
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
