<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { goto } from '$app/navigation';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import { ENTRY_TYPES } from '$lib/world';
  import {
    applyDismiss, applyRestore, applyResolved, chapterCountLabel, checkCountLabel, findingLink, focusIndexAfterRemoval,
    formatRanAt, plural, sortFindings, summarize, summaryLine
  } from '$lib/audit';
  import type { AuditFinding, AuditReport, EntryType } from '$lib/types';

  /** Sections with more findings than this start collapsed. */
  const AUTO_OPEN_MAX = 25;

  let report = $state<AuditReport | null>(null);
  let running = $state(false);
  let error = $state<string | null>(null);
  let status = $state('');
  let showDismissed = $state(false);
  let open = $state<Record<string, boolean>>({});
  let typeFor = $state<Record<string, EntryType>>({});
  let creating = $state<string | null>(null);

  const worldId = $derived(manuscript.book?.world_id ?? null);
  const summary = $derived(report ? summarize(report) : null);

  let ticket = 0;
  async function run(announce = false, newWorld = false) {
    const w = worldId;
    if (!w || (running && !newWorld)) return;
    const mine = ++ticket;
    running = true;
    error = null;
    try {
      const r = await data.runAudit(w, showDismissed);
      if (mine !== ticket) return; // a newer run (another world) owns the page now
      report = r;
      if (announce) {
        const s = summarize(r);
        status = `Audit finished. ${summaryLine(s)}`;
      }
    } catch (e) {
      if (mine === ticket) error = String(e);
    } finally {
      if (mine === ticket) running = false;
    }
  }
  // The audit runs on demand: once when the page opens (and again for another world), then only from "Run again".
  let auditedFor: string | null = null;
  $effect(() => {
    const w = worldId;
    if (w && w !== auditedFor) {
      const newWorld = auditedFor !== null;
      auditedFor = w;
      untrack(() => {
        if (newWorld) { report = null; open = {}; typeFor = {}; }
        void run(false, newWorld);
      });
    }
  });

  const isOpen = (id: string, n: number) => open[id] ?? n <= AUTO_OPEN_MAX;
  const keyOf = (f: AuditFinding) => `${f.check_id}\u0001${f.subject_key}`;
  const rowId = (checkId: string, i: number) => `act-${checkId}-${i}`;

  async function focusAfter(checkId: string, index: number) {
    await tick();
    const el = index < 0 ? document.getElementById(`h-${checkId}`) : document.getElementById(rowId(checkId, index));
    el?.focus();
  }

  function activeIndexOf(list: AuditFinding[], f: AuditFinding) {
    return list.filter((x) => !x.dismissed).indexOf(f);
  }

  async function dismiss(f: AuditFinding) {
    if (!worldId || !report) return;
    const before = sortFindings(report.checks.find((c) => c.check_id === f.check_id)?.findings ?? []);
    const idx = activeIndexOf(before, before.find((x) => x.subject_key === f.subject_key && !x.dismissed)!);
    try {
      await data.dismissFinding(worldId, f.check_id, f.subject_key);
    } catch (e) {
      error = String(e);
      return;
    }
    report = applyDismiss(report, f.check_id, f.subject_key, showDismissed);
    const c = report.checks.find((x) => x.check_id === f.check_id)!;
    status = `Dismissed “${f.title}”. ${plural(c.count, 'finding')} left in ${c.label}.`;
    await focusAfter(f.check_id, focusIndexAfterRemoval(idx, c.count));
  }

  async function restore(f: AuditFinding) {
    if (!worldId || !report) return;
    try {
      await data.restoreFinding(worldId, f.check_id, f.subject_key);
    } catch (e) {
      error = String(e);
      return;
    }
    report = applyRestore(report, f.check_id, f.subject_key);
    const c = report.checks.find((x) => x.check_id === f.check_id)!;
    status = `Restored “${f.title}”. ${plural(c.count, 'finding')} in ${c.label}.`;
    const list = sortFindings(c.findings);
    await focusAfter(f.check_id, list.findIndex((x) => x.subject_key === f.subject_key));
  }

  async function createEntry(f: AuditFinding) {
    if (!worldId || !report || f.target.kind !== 'name_candidate' || creating) return;
    const name = f.target.name;
    const type = typeFor[keyOf(f)] ?? 'character';
    const before = sortFindings(report.checks.find((c) => c.check_id === f.check_id)?.findings ?? []);
    const idx = activeIndexOf(before, before.find((x) => x.subject_key === f.subject_key && !x.dismissed)!);
    creating = keyOf(f);
    try {
      await data.createEntry(worldId, type, name);
    } catch (e) {
      error = String(e);
      creating = null;
      return;
    }
    creating = null;
    report = applyResolved(report, f.check_id, f.subject_key);
    const c = report.checks.find((x) => x.check_id === f.check_id)!;
    const label = ENTRY_TYPES.find((t) => t.type === type)?.label.toLowerCase() ?? type;
    status = `Created ${label} entry “${name}”. ${plural(c.count, 'finding')} left in ${c.label}.`;
    await focusAfter(f.check_id, focusIndexAfterRemoval(idx, c.count));
  }

  async function openChapter(id: string) {
    await manuscript.open(id);
    await goto('/write');
  }

  async function toggleDismissed() {
    await run();
    status = showDismissed ? 'Showing dismissed findings.' : 'Hiding dismissed findings.';
  }

  async function prune() {
    if (!worldId) return;
    try {
      const n = await data.pruneDismissals(worldId);
      await run();
      status = `Forgot ${plural(n, 'dismissal')} for problems that no longer exist.`;
    } catch (e) {
      error = String(e);
    }
  }
</script>

<main>
  <div class="head">
    <h1>World audit</h1>
    <button type="button" class="primary" onclick={() => run(true)} disabled={running || !worldId}>
      {running ? 'Running…' : 'Run again'}
    </button>
  </div>
  <p class="lead">
    Local checks on your world and manuscript. They run when you open this page or press Run again, not as you type.
    {#if report}<span class="when">Last run {formatRanAt(report.ran_at)}.</span>{/if}
  </p>

  <div class="toolbar">
    <label class="check">
      <input type="checkbox" bind:checked={showDismissed} onchange={toggleDismissed} />
      Show dismissed
    </label>
    {#if showDismissed && report && report.stale_dismissal_count > 0}
      <button type="button" onclick={prune}>
        Forget {plural(report.stale_dismissal_count, 'resolved dismissal')}
      </button>
    {/if}
  </div>

  <p class="status" role="status" aria-live="polite">{status}</p>
  {#if error}<div class="err" role="alert">{error}</div>{/if}

  {#if !report}
    <p class="empty">{running ? 'Running the audit…' : 'Loading…'}</p>
  {:else}
    <section class="summary" aria-labelledby="sum-h">
      <h2 id="sum-h">Summary</h2>
      <p class="lead">
        {summaryLine(summary!)}
        {#if report.dismissed_count > 0}{plural(report.dismissed_count, 'finding')} dismissed.{/if}
      </p>
      {#if summary!.total === 0}
        <p class="nothing">Nothing to report. Your world looks tidy.</p>
      {/if}
      <ul class="counts">
        {#each report.checks as c (c.check_id)}
          <li>
            <a href="#audit-{c.check_id}">{c.label}</a>
            <span class="n" class:zero={c.count === 0}>{c.count}</span>
          </li>
        {/each}
      </ul>
    </section>

    {#each report.checks as c (c.check_id)}
      {@const list = sortFindings(c.findings)}
      <section class="check-section" id="audit-{c.check_id}" aria-labelledby="h-{c.check_id}">
        <h2 id="h-{c.check_id}" tabindex="-1">
          {#if list.length === 0}
            <span class="static">{c.label}</span>
          {:else}
            <button type="button" id="toggle-{c.check_id}" class="toggle" aria-expanded={isOpen(c.check_id, list.length)}
                    aria-controls="panel-{c.check_id}"
                    onclick={() => (open[c.check_id] = !isOpen(c.check_id, list.length))}>
              <span aria-hidden="true" class="chev">{isOpen(c.check_id, list.length) ? '▾' : '▸'}</span>
              {c.label}
            </button>
          {/if}
          <span class="meta">{checkCountLabel(c)}</span>
        </h2>
        {#if list.length === 0}
          <p class="none">Nothing found.</p>
        {:else}
          <ul id="panel-{c.check_id}" class="findings" hidden={!isOpen(c.check_id, list.length)}>
            {#each list as f, i (f.subject_key)}
              {@const link = findingLink(f.target)}
              {@const aIdx = f.dismissed ? -1 : activeIndexOf(list, f)}
              <li class:dismissed={f.dismissed}>
                <div class="top">
                  <strong>{f.title}</strong>
                  <span class="sev {f.severity}">{f.severity === 'warning' ? 'Warning' : 'Note'}</span>
                  {#if f.dismissed}<span class="sev dis">Dismissed</span>{/if}
                </div>
                <p class="msg">{f.message}</p>
                {#if f.target.kind === 'name_candidate'}
                  <p class="where">In:
                    {#each f.target.chapters as ch, j (ch.chapter_id)}{j ? ', ' : ' '}<button type="button" class="linkbtn" onclick={() => openChapter(ch.chapter_id)}>{chapterCountLabel(ch)}</button>{/each}
                  </p>
                {/if}
                <div class="actions">
                  {#if f.target.kind === 'name_candidate' && !f.dismissed}
                    <label class="inline">
                      <span>Entry type</span>
                      <select value={typeFor[keyOf(f)] ?? 'character'}
                              onchange={(e) => (typeFor[keyOf(f)] = e.currentTarget.value as EntryType)}>
                        {#each ENTRY_TYPES as t (t.type)}<option value={t.type}>{t.label}</option>{/each}
                      </select>
                    </label>
                    <button type="button" class="primary" disabled={creating !== null} onclick={() => createEntry(f)}
                            aria-label="Create entry “{f.target.name}”">Create entry</button>
                  {/if}
                  {#if link?.type === 'href'}
                    <a class="btnlink" href={link.href}>{link.label}<span class="sr"> for {f.title}</span></a>
                  {:else if link?.type === 'chapter'}
                    <button type="button" class="linkbtn" onclick={() => openChapter(link.chapterId)}>{link.label}<span class="sr"> for {f.title}</span></button>
                  {/if}
                  {#if f.dismissed}
                    <button type="button" id={rowId(c.check_id, i)} onclick={() => restore(f)} aria-label="Restore “{f.title}”">Restore</button>
                  {:else}
                    <button type="button" id={rowId(c.check_id, aIdx)} onclick={() => dismiss(f)} aria-label="Dismiss “{f.title}”">Dismiss</button>
                  {/if}
                </div>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {/each}
  {/if}
</main>

<style>
  main { flex: 1; min-width: 0; overflow: auto; padding: 1.25rem 1.5rem; display: flex; flex-direction: column; gap: 0.7rem; align-items: stretch; }
  main > * { max-width: 52rem; }
  .head { display: flex; justify-content: space-between; align-items: center; gap: 1rem; }
  h1 { margin: 0; font-size: 1.3rem; }
  h2 { margin: 0; font-size: 1rem; display: flex; align-items: baseline; gap: 0.6rem; flex-wrap: wrap; }
  .lead { margin: 0; color: var(--muted); font-size: 0.9rem; }
  .when { margin-left: 0.3rem; }
  .toolbar { display: flex; gap: 1rem; align-items: center; flex-wrap: wrap; }
  .status { margin: 0; min-height: 1.2em; font-size: 0.85rem; color: var(--muted); }
  .err { background: #b3261e; color: #fff; padding: 0.4rem 0.6rem; border-radius: var(--radius); font-size: 0.85rem; }
  .empty, .none { color: var(--muted); margin: 0.3rem 0 0; }
  button, select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); font: inherit; }
  button:hover:not(:disabled) { background: var(--hover); }
  button:disabled { opacity: 0.6; cursor: default; }
  button.primary { background: var(--accent-soft); border-color: var(--accent); }
  label.check { display: flex; gap: 0.4rem; align-items: center; }
  label.inline { display: flex; gap: 0.4rem; align-items: center; font-size: 0.85rem; color: var(--muted); }
  select { padding: 0.25rem 0.4rem; }
  .summary { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); background: var(--surface); padding: calc(0.8rem * var(--density)) calc(1rem * var(--density)); display: flex; flex-direction: column; gap: calc(0.4rem * var(--density)); }
  .nothing { margin: 0; font-weight: 600; }
  .counts { list-style: none; margin: 0.2rem 0 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr)); gap: 0.2rem 1.5rem; }
  .counts li { display: flex; justify-content: space-between; gap: 0.5rem; font-size: 0.9rem; }
  .counts a { color: var(--accent); }
  .n { font-variant-numeric: tabular-nums; font-weight: 600; }
  .n.zero { color: var(--muted); font-weight: normal; }
  .check-section { display: flex; flex-direction: column; gap: 0.4rem; border-top: 1px solid var(--divider); padding-top: 0.6rem; }
  .toggle { background: none; border: none; padding: 0.15rem 0.3rem; font-size: 1rem; font-weight: 600; display: inline-flex; gap: 0.4rem; align-items: center; border-radius: var(--radius); }
  .static { font-weight: 600; padding: 0.15rem 0.3rem; }
  .chev { width: 1em; display: inline-block; }
  .meta { font-size: 0.8rem; font-weight: normal; color: var(--muted); }
  .findings { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.4rem; }
  .findings[hidden] { display: none; }
  .findings li { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); padding: calc(0.55rem * var(--density)) calc(0.8rem * var(--density)); background: var(--surface); }
  .findings li.dismissed { opacity: 0.75; border-style: dashed; }
  .top { display: flex; gap: 0.5rem; align-items: baseline; flex-wrap: wrap; }
  .sev { font-size: 0.7rem; text-transform: uppercase; letter-spacing: 0.05em; border: 1px solid var(--divider); border-radius: 3px; padding: 0 0.3rem; color: var(--muted); }
  .sev.warning { border-color: var(--accent); color: var(--fg); }
  .msg, .where { margin: 0.25rem 0 0; font-size: 0.9rem; }
  .actions { display: flex; gap: 0.5rem; align-items: center; flex-wrap: wrap; margin-top: 0.45rem; }
  .linkbtn { background: none; border: none; padding: 0; color: var(--accent); text-decoration: underline; font: inherit; cursor: pointer; }
  .btnlink { color: var(--accent); font-size: 0.9rem; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
</style>
