<script lang="ts">
  import '../app.css';
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { settings } from '$lib/stores/settings.svelte';
  import { bookStyle } from '$lib/stores/bookStyle.svelte';
  import SettingsMenu from '$lib/components/SettingsMenu.svelte';

  let { children } = $props();
  let theme = $state('light');

  onMount(() => {
    try { theme = localStorage.getItem('theme') ?? 'light'; } catch {}
    void settings.load();
    void manuscript.init().then(() => bookStyle.load(manuscript.book?.book_id));
    const onHide = () => void manuscript.flush();
    window.addEventListener('beforeunload', onHide);
    window.addEventListener('blur', onHide);
    return () => { window.removeEventListener('beforeunload', onHide); window.removeEventListener('blur', onHide); };
  });
  $effect(() => {
    document.documentElement.dataset.theme = theme;
    try { localStorage.setItem('theme', theme); } catch {}
  });
</script>

<div class="app">
  <header>
    <strong>{manuscript.book?.title ?? 'WorldForge'}</strong>
    <nav aria-label="Main"><a href="/write" aria-current={page.url.pathname.startsWith('/write') ? 'page' : undefined}>Write</a>
      <a href="/read" aria-current={page.url.pathname.startsWith('/read') ? 'page' : undefined}>Read</a>
      <a href="/world" aria-current={page.url.pathname.startsWith('/world') ? 'page' : undefined}>World</a>
      <a href="/glossary" aria-current={page.url.pathname.startsWith('/glossary') ? 'page' : undefined}>Glossary</a>
      <a href="/graph" aria-current={page.url.pathname.startsWith('/graph') ? 'page' : undefined}>Graph</a>
      <a href="/import" aria-current={page.url.pathname.startsWith('/import') ? 'page' : undefined}>Import</a></nav>
    <span class="grow"></span>
    <span class="status" aria-live="polite">
      {manuscript.saveState === 'saved' ? 'Saved' : manuscript.saveState === 'error' ? 'Save failed' : 'Saving…'}
    </span>
    <label>Theme
      <select bind:value={theme}>
        <option value="light">Light</option><option value="dark">Dark</option><option value="high-contrast">High contrast</option>
      </select>
    </label>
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
  label { font-size: 0.8rem; display: flex; gap: 0.4rem; align-items: center; }
  select { background: var(--bg); border: 1px solid var(--border); border-radius: 4px; padding: 0.15rem 0.3rem; }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; }
  .body { flex: 1; min-height: 0; display: flex; }
</style>
