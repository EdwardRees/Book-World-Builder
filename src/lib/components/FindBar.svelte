<script lang="ts">
  import { onDestroy, untrack, tick as tick_ } from 'svelte';
  import type { Editor } from '@tiptap/core';
  import { findBar, findOptions, lockOf, lockEditor, unlockEditor } from '$lib/findBarState.svelte';
  import { scanBook, replaceInBook, type BookScan } from '$lib/findBook';
  import type { FindOptions } from '$lib/findReplace';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { MAX_HIGHLIGHTS } from '$lib/editor/extensions/findReplace';

  let { editor, onclose }: { editor: Editor | undefined; onclose: () => void } = $props();

  let findInput = $state<HTMLInputElement>();
  let tick = $state(0);
  let ticks = 0;
  let scan = $state.raw<BookScan | null>(null);
  let err = $state<string | null>(null);
  let busy = $state(false);
  /**
   * Set while the "Replace N matches in M chapters?" row is showing: the (fresh) scan it will apply and the search
   * it was made with. Confirming uses only these, never the live fields (which are read-only meanwhile; a change
   * from elsewhere, such as Ctrl+F with a selection, cancels the question).
   */
  interface Ask { query: string; replacement: string; options: FindOptions }
  let confirm = $state.raw<(Ask & { scan: BookScan }) | null>(null);
  /** The fields cannot change while a whole-book replace is being asked or run. */
  const frozen = $derived(!!confirm || busy);
  let seq = 0;
  /** True once the bar is gone: a scan or replace that resumes afterwards must not open the question. */
  let destroyed = false;
  /** Bumped when the open chapter's text changes, so the whole-book counts are read again. */
  let rescan = $state(0);
  let docTimer: ReturnType<typeof setTimeout> | undefined;
  let immediate = false;
  let replaceAllBtn = $state<HTMLButtonElement>();
  let cancelBtn = $state<HTMLButtonElement>();
  let scanned = false;
  /** This bar's identity for the editor locks: a lock is only released by the bar (and run) that took it. */
  const me = {};
  /** The editor this bar's pre-replace scan or open question locked (`scanning`), if any. */
  let held: Editor | undefined;

  export function focusFind() {
    findInput?.focus();
    findInput?.select();
  }

  const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));
  const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  const api = () => (editor && !editor.isDestroyed ? editor.storage.findReplace.api : null);

  // The editor's own match state, re-read after every transaction.
  const fs = $derived.by(() => {
    void tick;
    const a = api();
    return a && editor ? a.state(editor.view) : null;
  });

  $effect(() => {
    const ed = editor;
    if (!ed) return;
    const bump = ({ transaction }: { transaction?: { docChanged: boolean } } = {}) => {
      tick = ++ticks;
      if (transaction?.docChanged && findBar.scope === 'book' && findBar.query && !confirm) {
        clearTimeout(docTimer);
        // the rescan saves and re-reads every chapter, so wait for a real pause in the typing
        docTimer = setTimeout(() => { rescan++; }, 1000);
      }
    };
    ed.on('transaction', bump);
    bump();
    return () => { ed.off('transaction', bump); clearTimeout(docTimer); };
  });

  // Apply the query to the editor (and again whenever the editor remounts), selecting the first match without taking focus.
  $effect(() => {
    const ed = editor;
    void findBar.query; void findBar.caseSensitive; void findBar.wholeWord;
    if (!ed || ed.isDestroyed) return;
    untrack(() => {
      const a = ed.storage.findReplace.api;
      if (!a) return;
      a.set(ed.view, { query: findBar.query, options: findOptions(), replacement: findBar.replacement });
      const n = a.state(ed.view).matches.length;
      if (n) a.goTo(ed.view, findBar.pending === 'last' ? n - 1 : 0);
      // after a hop to another chapter the button that had focus is gone; keep the keyboard in the bar
      if (findBar.pending && (!document.activeElement || document.activeElement === document.body)) findInput?.focus();
      findBar.pending = null;
    });
  });
  $effect(() => {
    const ed = editor;
    const r = findBar.replacement;
    if (!ed || ed.isDestroyed) return;
    untrack(() => ed.storage.findReplace.api?.set(ed.view, { replacement: r }));
  });

  /**
   * Saves pending typing, then reads every chapter from the database. Null (with `err` set) when it cannot be trusted.
   * Given a `replacement`, the scan also counts what a replace would change.
   */
  async function freshScan(query: string, options: FindOptions, replacement?: string): Promise<BookScan | null> {
    const bookId = manuscript.book?.book_id;
    if (!bookId) return null;
    await manuscript.flush();
    if (manuscript.saveState === 'error') {
      err = `Your latest changes could not be saved${manuscript.error ? ` (${manuscript.error})` : ''}, so the whole book was not searched.`;
      return null;
    }
    const ids = manuscript.chapters.map((c) => c.id);
    return replacement === undefined ? scanBook(bookId, ids, query, options) : scanBook(bookId, ids, query, options, replacement);
  }

  $effect(() => {
    void findBar.query; void findBar.caseSensitive; void findBar.wholeWord; void rescan;
    const book = findBar.scope === 'book' && findBar.query && manuscript.book?.book_id;
    seq++;
    if (!book) { scan = null; return; }
    const my = seq;
    const t = setTimeout(async () => {
      try {
        const s = await freshScan(findBar.query, findOptions());
        if (my === seq && !confirm) { scan = s; if (s) err = null; }
      } catch (e) {
        if (my === seq) { scan = null; err = `Could not search the whole book: ${msg(e)}`; }
      }
    }, immediate ? 0 : scanned ? 250 : 0);
    scanned = true; immediate = false;
    return () => clearTimeout(t);
  });

  const changed = () => { findBar.message = ''; err = null; };
  const SEARCHING = 'Searching…';
  /** The matches Replace all would change in a chapter (every match when the scan was made without a replacement). */
  const toReplace = (c: BookScan['chapters'][number]) => c.replaceCount ?? c.count;

  const chaptersWithMatches = $derived((scan?.chapters ?? []).filter((c) => c.count > 0));
  const status = $derived.by(() => {
    if (findBar.message) return findBar.message;
    if (!findBar.query) return '';
    const capped = fs && fs.matches.length > MAX_HIGHLIGHTS ? ` (the ${MAX_HIGHLIGHTS.toLocaleString('en')} nearest highlighted)` : '';
    const here = fs && fs.matches.length ? `${fs.current + 1} of ${fs.matches.length}${capped}` : '';
    if (findBar.scope === 'chapter') return here || 'No matches';
    if (!scan) return here ? `${here} in this chapter` : SEARCHING;
    if (scan.total === 0) return 'No matches';
    return `${plural(scan.total, 'match', 'matches')} in ${plural(chaptersWithMatches.length, 'chapter', 'chapters')}${here ? ` · ${here} in this chapter` : ''}`;
  });
  /** What the polite live region says: not "Searching…" (it would be read on every keystroke), only the outcome. */
  const announced = $derived(status === SEARCHING ? '' : status);
  const sameAsk = (a: Ask) =>
    a.query === findBar.query && a.replacement === findBar.replacement &&
    a.options.caseSensitive === findBar.caseSensitive && a.options.wholeWord === findBar.wholeWord && findBar.scope === 'book';
  // A change to the search while the question is showing (only possible from outside the bar) cancels the question.
  $effect(() => {
    void findBar.query; void findBar.replacement; void findBar.caseSensitive; void findBar.wholeWord; void findBar.scope;
    untrack(() => { if (confirm && !busy && !sameAsk(confirm)) dropConfirm(false); });
  });

  async function hop(id: string, which: 'first' | 'last') {
    if (lockRefused()) return; // switching chapters mid-replace would race its reload
    findBar.pending = which;
    try { await manuscript.open(id); }
    catch (e) { findBar.pending = null; err = `Could not open the chapter: ${msg(e)}`; }
  }

  /** The chapter to move to when the open one has no further match in this direction (null: stay in it). */
  function neighbour(dir: 1 | -1): string | null {
    const list = scan?.chapters;
    if (findBar.scope !== 'book' || !list?.length) return null;
    const at = list.findIndex((c) => c.id === manuscript.current?.id);
    for (let k = 1; k <= list.length; k++) {
      const c = list[(((at + dir * k) % list.length) + list.length) % list.length];
      if (c.count > 0 && c.id !== manuscript.current?.id) return c.id;
    }
    return null;
  }

  function step(dir: 1 | -1) {
    const a = api();
    if (!a || !editor || confirm || busy) return; // as the disabled Previous / Next buttons: Enter must not move either
    const s = a.state(editor.view);
    const atEnd = dir === 1 ? s.current >= s.matches.length - 1 : s.current <= 0;
    if (!s.matches.length || atEnd) {
      const id = neighbour(dir);
      if (id) { void hop(id, dir === 1 ? 'first' : 'last'); return; }
    }
    if (dir === 1) a.next(editor.view); else a.prev(editor.view);
  }

  /**
   * Refuses to change an editor that a replace is writing to (possibly started from a bar that has since closed),
   * or that holds old text after a failed reload (changing it would be saved over the replaced chapter).
   */
  function lockRefused(ed = editor) {
    const l = lockOf(ed);
    if (l === 'stale') err = 'This chapter was replaced but could not be reloaded here. Reopen the chapter before searching and replacing again.';
    else if (l === 'replacing') err = 'A replace is still running. Wait for it to finish, then try again.';
    else return false;
    return true;
  }

  function replaceOne() {
    const a = api();
    if (!a || !editor || confirm || busy || lockRefused()) return;
    a.replaceCurrent(editor.view);
    if (findBar.scope === 'book' && findBar.query) { clearTimeout(docTimer); immediate = true; rescan++; }
  }

  async function replaceAll() {
    const a = api();
    const ed = editor; // this run's editor: the prop may point at another one by the time the scan returns
    if (!a || !ed || !findBar.query) return;
    if (lockRefused(ed)) return;
    err = null; findBar.message = '';
    if (findBar.scope === 'chapter') {
      const n = a.replaceAll(ed.view);
      findBar.message = n ? `Replaced ${plural(n, 'match', 'matches')}.` : 'No matches';
      return;
    }
    if (busy || confirm) return;
    // before the scan, so typing during it cannot make the replace stale; refused if a stronger lock appeared
    if (!lockEditor(ed, 'scanning', me)) { lockRefused(ed); return; }
    held = ed;
    busy = true;
    seq++;
    const ask: Ask = { query: findBar.query, replacement: findBar.replacement, options: findOptions() };
    let keep = false;
    try {
      const s = await freshScan(ask.query, ask.options, ask.replacement);
      if (destroyed || !s || editor !== ed || !sameAsk(ask)) return;
      scan = s; // the list and Next/Previous use `count` (every match); the question uses `replaceCount`
      if ((s.replaceTotal ?? s.total) === 0) {
        findBar.message = s.total ? `Nothing to replace: every match already reads "${ask.replacement}".` : 'No matches';
        return;
      }
      confirm = { ...ask, scan: s };
      keep = true;
    } catch (e) {
      err = `Could not search the whole book: ${msg(e)}`;
    } finally {
      busy = false;
      if (!keep) { unlockEditor(ed, 'scanning', me); if (held === ed) held = undefined; }
    }
    if (keep && !destroyed) { await tick_(); cancelBtn?.focus(); }
  }

  function dropConfirm(refocus: boolean) {
    confirm = null;
    if (held) unlockEditor(held, 'scanning', me);
    held = undefined;
    if (refocus) replaceAllBtn?.focus();
  }
  const cancelConfirm = () => dropConfirm(true);

  async function confirmReplace() {
    const c = confirm;
    const bookId = manuscript.book?.book_id;
    const ed = held ?? editor;
    if (!c || !bookId || !ed) return;
    // only this run releases it, even if the bar is closed meanwhile
    if (!lockEditor(ed, 'replacing', me)) { lockRefused(ed); return; }
    held = undefined;
    busy = true; err = null;
    manuscript.replacing = true; // no chapter switch (outline, links) until the write and reload are done
    let reloadFailed = false;
    try {
      await manuscript.flush();
      if (manuscript.saveState === 'error') {
        err = `Your latest changes could not be saved${manuscript.error ? ` (${manuscript.error})` : ''}, so nothing was replaced.`;
        return;
      }
      const r = await replaceInBook(bookId, c.scan, c.query, c.replacement, c.options);
      findBar.message = r.replaced
        ? `Replaced ${plural(r.replaced, 'match', 'matches')} in ${plural(r.chapters, 'chapter', 'chapters')}. Each chapter's earlier text is in History.`
        : 'No matches';
      try {
        await manuscript.reloadAfterReplace();
      } catch {
        // The database changed but this editor still holds the old text: keep it read-only so a keystroke cannot save the old text back.
        reloadFailed = true;
        findBar.message = '';
        err = 'The text was replaced, but the chapter could not be reloaded. Reopen the chapter to see the changes.';
      }
    } catch (e) {
      err = `Nothing was replaced: ${msg(e)}`;
    } finally {
      confirm = null;
      busy = false;
      manuscript.replacing = false;
      if (reloadFailed) lockEditor(ed, 'stale', me); else unlockEditor(ed, 'replacing', me);
    }
    if (!reloadFailed && !destroyed) replaceAllBtn?.focus();
  }
  onDestroy(() => {
    destroyed = true;
    if (held) unlockEditor(held, 'scanning', me);
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    // first Escape answers the question with Cancel; the next one closes the bar
    if (confirm && !busy) cancelConfirm(); else onclose();
  }
  function findKeys(e: KeyboardEvent) {
    if (e.key === 'Enter') { e.preventDefault(); step(e.shiftKey ? -1 : 1); }
  }
  function replaceKeys(e: KeyboardEvent) {
    if (e.key === 'Enter') { e.preventDefault(); replaceOne(); }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="find" role="search" aria-label="Find and replace" {onkeydown}>
  <div class="row">
    <label>Find
      <input bind:this={findInput} aria-label="Find" value={findBar.query} onkeydown={findKeys} autocomplete="off" readonly={frozen}
             oninput={(e) => { findBar.query = e.currentTarget.value; changed(); }} />
    </label>
    <label>Replace with
      <input aria-label="Replace with" value={findBar.replacement} onkeydown={replaceKeys} autocomplete="off" readonly={frozen}
             oninput={(e) => { findBar.replacement = e.currentTarget.value; }} />
    </label>
    <label class="inline"><input type="checkbox" aria-label="Match case" checked={findBar.caseSensitive} disabled={frozen}
        onchange={(e) => { findBar.caseSensitive = e.currentTarget.checked; changed(); }} /> Match case</label>
    <label class="inline"><input type="checkbox" aria-label="Whole word" checked={findBar.wholeWord} disabled={frozen}
        onchange={(e) => { findBar.wholeWord = e.currentTarget.checked; changed(); }} /> Whole word</label>
    <label>Search in
      <select aria-label="Search in" value={findBar.scope} disabled={frozen}
              onchange={(e) => { findBar.scope = e.currentTarget.value as 'chapter' | 'book'; changed(); }}>
        <option value="chapter">This chapter</option>
        <option value="book">Whole book</option>
      </select>
    </label>
  </div>
  <div class="row">
    <button type="button" onclick={() => step(-1)} disabled={!findBar.query || !!confirm || busy}>Previous</button>
    <button type="button" onclick={() => step(1)} disabled={!findBar.query || !!confirm || busy}>Next</button>
    <button type="button" onclick={replaceOne} disabled={!fs?.matches.length || !!confirm || busy}
            title={findBar.scope === 'book' ? 'Replaces in the open chapter only' : undefined}>Replace</button>
    <button type="button" bind:this={replaceAllBtn} onclick={replaceAll} aria-disabled={!findBar.query || undefined}>Replace all</button>
    <button type="button" onclick={onclose}>Close</button>
    <span class="status" aria-hidden="true">{status}</span>
    <span class="sr-only" role="status" aria-live="polite">{announced}</span>
  </div>
  {#if confirm}
    <div class="row confirm" role="alertdialog" aria-label="Confirm replace all">
      <span>Replace {plural(confirm.scan.replaceTotal ?? confirm.scan.total, 'match', 'matches')} in {plural(confirm.scan.chapters.filter((c) => toReplace(c) > 0).length, 'chapter', 'chapters')}?</span>
      <button type="button" onclick={confirmReplace} disabled={busy}>Replace</button>
      <button type="button" bind:this={cancelBtn} onclick={cancelConfirm} disabled={busy}>Cancel</button>
    </div>
  {/if}
  {#if err}<div class="err" role="alert">{err}</div>{/if}
  {#if findBar.scope === 'book' && chaptersWithMatches.length}
    <ul class="list" aria-label="Matches by chapter">
      {#each chaptersWithMatches as c (c.id)}
        <li>
          <button type="button" aria-label="{c.label}, {plural(c.count, 'match', 'matches')}" aria-current={c.id === manuscript.current?.id ? 'true' : undefined}
                  disabled={!!confirm || busy} onclick={() => hop(c.id, 'first')}><span>{c.label}</span> <span class="count">{c.count}</span></button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .find { padding: 0.4rem 0.75rem; border-bottom: 1px solid var(--divider); background: var(--accent-soft); font-size: 0.8rem; display: flex; flex-direction: column; gap: 0.4rem; }
  .row { display: flex; flex-wrap: wrap; gap: 0.6rem; align-items: end; }
  label { display: flex; flex-direction: column; gap: 0.15rem; }
  label.inline { flex-direction: row; align-items: center; gap: 0.3rem; }
  input:not([type='checkbox']), select { background: var(--bg); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.25rem 0.4rem; min-width: 11rem; }
  select { min-width: 0; }
  button { background: var(--bg); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.6rem; cursor: pointer; }
  button:disabled { opacity: 0.5; cursor: default; }
  .status { margin-left: auto; color: var(--muted); }
  .sr-only { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0; }
  input:read-only:not([type='checkbox']) { opacity: 0.7; }
  .confirm { align-items: center; font-weight: 600; }
  .err { color: var(--danger, #b00020); }
  .list { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 0.3rem; max-height: 7rem; overflow: auto; }
  .list button { display: flex; gap: 0.5rem; }
  .list button[aria-current='true'] { border-color: var(--accent); }
  .count { color: var(--muted); font-variant-numeric: tabular-nums; }
</style>
