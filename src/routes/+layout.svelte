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
  import SideNav from '$lib/components/SideNav.svelte';
  import { goto } from '$app/navigation';
  import { NAV, areaTarget, locate, navFor } from '$lib/nav';
  import { dataReady, inTauri } from '$lib/data';
  import { web } from '$lib/stores/web.svelte';
  import WebNotices from '$lib/components/WebNotices.svelte';
  import WebStatus from '$lib/components/WebStatus.svelte';

  let { children } = $props();

  // The docked extension panels. The browser build removes this import at compile time, so none of it is in that bundle.
  const panelDock = __WF_DESKTOP__ && inTauri ? import('$lib/extensions/PanelDock.svelte') : null;
  const frameLayer = __WF_DESKTOP__ && inTauri ? import('$lib/extensions/FrameLayer.svelte') : null;

  // In a browser the wasm core loads first (instant on desktop); nothing talks to the data layer until it is ready.
  type BootState = 'loading' | 'ready' | { error: string; locked: boolean };
  let boot = $state<BootState>(inTauri ? 'ready' : 'loading');

  /** Starts (or, from "Try again", restarts) the data layer. */
  let attempting = false;
  /** `quiet` retries (while the "already open" screen shows) leave the screen alone unless they succeed. */
  function start(quiet = false) {
    if (attempting) return;
    attempting = true;
    if (!inTauri && !quiet) boot = 'loading';
    dataReady().finally(() => { attempting = false; }).then(
      () => {
        boot = 'ready';
        void themeStore.load();
        void settings.load();
        // the header switcher lists the books of every world, so the shelf loads with the active book
        void manuscript.init().then(() => Promise.all([web.refreshHasData(), manuscript.refreshShelf().catch((e) => { manuscript.error = String(e); })]));
        void web.init().then(() => web.refreshHasData());
      },
      (e) => { boot = { error: e instanceof Error ? e.message : String(e), locked: (e as { code?: string })?.code === 'locked' }; }
    );
  }

  // While another tab holds the book, keep checking: the moment it closes this tab carries on by itself.
  $effect(() => {
    if (typeof boot === 'object' && boot.locked) {
      const t = setInterval(() => start(true), 2500);
      return () => clearInterval(t);
    }
  });

  // The book style follows the active book (switching books, or opening a chapter of another book).
  $effect(() => {
    const id = manuscript.book?.book_id;
    untrack(() => void bookStyle.load(id));
  });

  /** Switching from the header (possibly to another world's book); the shelf then reloads so it marks the new active book. */
  async function switchFromHeader(bookId: string) {
    await manuscript.switchBook(bookId);
    try { await manuscript.refreshShelf(); } catch (e) { manuscript.error = String(e); }
  }

  const here = $derived(locate(page.url.pathname));
  // Narrow windows show the page list as a sheet; it is closed unless opened, and closes on navigation.
  let narrow = $state(false);
  let sheetOpen = $state(false);
  const listOpen = $derived(narrow ? sheetOpen : !settings.navCollapsed);
  function setListOpen(v: boolean) {
    if (narrow) sheetOpen = v;
    else void settings.setNavCollapsed(!v);
  }
  $effect(() => { page.url.pathname; untrack(() => (sheetOpen = false)); });

  // Remember the last page visited in each area (once the settings are read, so nothing stored is overwritten),
  // and open it when an area's tab is clicked.
  $effect(() => {
    const path = page.url.pathname;
    if (settings.loaded) untrack(() => void settings.visit(path));
  });
  function openArea(areaId: string) {
    if (narrow) return; // the tab opens the page-list sheet there, which is how you pick a page
    const href = areaTarget(areaId, settings.lastPages);
    if (href) void goto(href);
  }

  onMount(() => {
    const mq = window.matchMedia('(max-width: 639px)');
    narrow = mq.matches;
    const onMq = () => { narrow = mq.matches; sheetOpen = false; };
    mq.addEventListener('change', onMq);
    themeStore.applyCached();
    start();
    // A restore replaces the database, so nothing still in memory may be written after it.
    const onHide = () => { if (!web.restoring) void manuscript.flush(); };
    const onVisibility = () => { if (document.visibilityState === 'hidden') onHide(); };
    const recheck = setInterval(() => { if (boot === 'ready') void web.refreshHasData(); }, 10 * 60_000);
    window.addEventListener('beforeunload', onHide);
    window.addEventListener('blur', onHide);
    document.addEventListener('visibilitychange', onVisibility);
    return () => {
      mq.removeEventListener('change', onMq);
      clearInterval(recheck);
      window.removeEventListener('beforeunload', onHide);
      window.removeEventListener('blur', onHide);
      document.removeEventListener('visibilitychange', onVisibility);
    };
  });
</script>

{#if boot !== 'ready'}
  <main class="boot">
    {#if boot === 'loading'}
      <p role="status">Loading InkAlly…</p>
    {:else if boot.locked}
      <h1>InkAlly is already open in another tab</h1>
      <p role="alert">To keep your book safe, InkAlly can only be open in one tab or window at a time. Switch to
        the other one, or close it and this page will carry on by itself (or press Try again).</p>
      <p><button type="button" onclick={() => start()}>Try again</button></p>
    {:else}
      <h1>InkAlly could not start</h1>
      <p role="alert">{boot.error}</p>
      <p><button type="button" onclick={() => (inTauri ? location.reload() : start())}>Try again</button></p>
    {/if}
  </main>
{:else if page.url.pathname.startsWith('/print')}
  {@render children()}
{:else}
<div class="app">
  <header>
    <BookSwitcher shelf={manuscript.shelf} activeId={manuscript.book?.book_id ?? null}
                  fallbackTitle={manuscript.book?.title ?? 'InkAlly'} onselect={switchFromHeader} />
    <span class="grow"></span>
    <span class="status" aria-live="polite">
      {manuscript.saveState === 'saved' ? 'Saved' : manuscript.saveState === 'error' ? 'Save failed' : 'Saving…'}
    </span>
    <WebStatus />
    <ThemePicker />
    <SettingsMenu />
  </header>
  <WebNotices />
  {#if manuscript.error}<div class="err" role="alert">{manuscript.error}</div>{/if}
  <div class="shell">
    <SideNav areas={navFor(inTauri, NAV, settings.extensions ? new Set(['extensions']) : new Set())} activeAreaId={here?.area.id ?? null} activeHref={here?.page.href ?? null}
             open={listOpen} {narrow} onopenchange={setListOpen} onnavigate={() => { if (narrow) sheetOpen = false; }}
             lastPages={settings.lastPages} onopenarea={openArea} />
    <div class="body">{@render children()}</div>
    {#if panelDock && settings.extensions}{#await panelDock then m}{@const Dock = m.default}<Dock />{/await}{/if}
    {#if frameLayer && settings.extensions}{#await frameLayer then m}{@const Layer = m.default}<Layer />{/await}{/if}
  </div>
</div>
{/if}

<style>
  .boot { min-height: 100vh; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 0.5rem; padding: 2rem; text-align: center; }
  .boot h1 { font-size: 1.25rem; margin: 0; }
  /* Contains absolutely positioned descendants (the visually hidden live regions inside scrolled panes), which would
     otherwise be placed against the page and make the whole window scroll into blank space. */
  .app { display: flex; flex-direction: column; height: 100vh; position: relative; overflow: hidden; }
  header { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem 1rem; padding: 0.5rem 1rem; border-bottom: 1px solid var(--divider); background: var(--surface); }
  .grow { flex: 1; }
  .status { font-size: 0.8rem; color: var(--muted); }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; }
  .shell { flex: 1; min-height: 0; display: flex; }
  .body { flex: 1; min-height: 0; min-width: 0; display: flex; }
</style>
