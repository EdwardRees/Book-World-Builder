<script lang="ts">
  /**
   * "Join a series…": brings a standalone book (and its world) into a series, or combines it with another standalone
   * book as a new series. Three steps: pick where it goes (a new series needs a name), review entries that look like
   * ones already there (each kept separate unless the writer chooses to merge it), then confirm. Errors from the
   * preview or the join show here and the dialog stays open; nothing changes. Focus moves in on open (and to each
   * step's summary, and to the dialog while busy or after an error), Tab stays inside, Escape cancels. Props and callbacks only: the page takes the backup and joins, then closes it.
   */
  import { onMount, tick } from 'svelte';
  import { plural } from '$lib/books';
  import { defaultChoices, setMerge, type JoinTarget } from '$lib/joinReview';
  import type { JoinChoice, JoinPreview } from '$lib/types';
  import BackupNote from './BackupNote.svelte';

  let {
    bookTitle,
    targets,
    seriesOfOneName = null,
    isWeb = false,
    onpreview,
    onconfirm,
    oncancel
  }: {
    bookTitle: string;
    targets: JoinTarget[];
    /** The joining book's own series name when it is a named series of one (that name goes with its world). */
    seriesOfOneName?: string | null;
    /** The in-browser build: no safety backup is taken, so the confirm step links to the Backup page instead. */
    isWeb?: boolean;
    onpreview: (targetWorldId: string) => Promise<JoinPreview>;
    /** Backs up and joins; rejects (with a message to show) when anything refuses. */
    onconfirm: (targetWorldId: string, choices: JoinChoice[], newSeriesName: string | null) => Promise<void>;
    oncancel: () => void;
  } = $props();

  type Step = 'pick' | 'review' | 'confirm';
  let step = $state<Step>('pick');
  let targetId = $state<string | null>(null);
  let name = $state('');
  let preview = $state<JoinPreview | null>(null);
  let choices = $state<JoinChoice[]>([]);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let box: HTMLDivElement | undefined = $state();

  const target = $derived(targets.find((t) => t.worldId === targetId) ?? null);
  const canNext = $derived(!!target && (!target.standalone || name.trim() !== ''));
  const merging = $derived(choices.filter((c) => c.merge_into !== null).length);
  const mergeOf = (id: string) => choices.find((c) => c.incoming_id === id)?.merge_into ?? null;

  /** What Tab can reach: radios only by their group's checked one (or the first when none is), as the browser does. */
  function focusables(): HTMLElement[] {
    if (!box) return [];
    return [...box.querySelectorAll<HTMLElement>('input:not([disabled]), button:not([disabled]), a[href]')].filter((el) => {
      if (!(el instanceof HTMLInputElement) || el.type !== 'radio') return true;
      const group = [...box!.querySelectorAll<HTMLInputElement>(`input[type=radio][name="${el.name}"]`)];
      return group.some((r) => r.checked) ? el.checked : group[0] === el;
    });
  }
  /** Focuses the step's lead paragraph (so its summary is read), or else the first control. */
  async function focusStep() {
    await tick();
    (box?.querySelector<HTMLElement>('[data-lead]') ?? focusables()[0])?.focus();
  }
  /** Shows why a step failed. Focus stays on the dialog (moved there while busy, as the buttons are disabled). */
  function fail(err: unknown) {
    error = String(err);
    box?.focus();
  }
  /** Starts a step's work: the buttons are disabled meanwhile, so focus moves to the dialog rather than the page. */
  function start() {
    error = null;
    busy = true;
    box?.focus();
  }
  onMount(() => { void focusStep(); });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (!busy) oncancel();
      return;
    }
    if (e.key !== 'Tab') return;
    const f = focusables();
    if (!f.length) return;
    const first = f[0], last = f[f.length - 1];
    // from the first control, or from the dialog or a step's lead paragraph (not in the list), Shift+Tab wraps
    if (e.shiftKey && f.indexOf(document.activeElement as HTMLElement) <= 0) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  }

  async function go(next: Step) {
    error = null;
    step = next;
    await focusStep();
  }
  async function toReview(e: SubmitEvent) {
    e.preventDefault();
    if (!target || !canNext || busy) return;
    // the same target again (after Back) keeps the merge choices already made
    const same = preview?.target_world_id === target.worldId;
    start();
    try {
      preview = await onpreview(target.worldId);
      if (!same) choices = defaultChoices(preview);
    } catch (err) {
      fail(err);
      return;
    } finally {
      busy = false;
    }
    await go(preview.matches.length ? 'review' : 'confirm');
  }
  function toConfirm(e: SubmitEvent) {
    e.preventDefault();
    void go('confirm');
  }
  async function join(e: SubmitEvent) {
    e.preventDefault();
    if (!target || busy) return;
    start();
    try {
      await onconfirm(target.worldId, choices, target.standalone ? name.trim() : null);
    } catch (err) {
      fail(err);
    } finally {
      busy = false;
    }
  }
</script>

<div class="scrim">
  <div class="dlg" role="dialog" aria-modal="true" aria-labelledby="join-t" bind:this={box} {onkeydown} tabindex="-1">
    <h3 id="join-t">Join “{bookTitle}” to a series</h3>
    <div role="alert">{#if error}<p class="err">{error}</p>{/if}</div>

    {#if step === 'pick'}
      {#if targets.length === 0}
        <p>There is no series or other book to join yet.</p>
        <div class="btns"><button type="button" class="btn" onclick={oncancel}>Close</button></div>
      {:else}
        <form onsubmit={toReview}>
          <fieldset>
            <legend>Where should “{bookTitle}” go?</legend>
            {#each targets as t (t.worldId)}
              <label class="opt"><input type="radio" name="join-target" value={t.worldId} bind:group={targetId} /> {t.label}</label>
            {/each}
          </fieldset>
          {#if target?.standalone}
            <label class="field" for="join-series-name">Name of the new series</label>
            <input id="join-series-name" bind:value={name} required maxlength="80" aria-describedby="join-name-hint" />
            <p id="join-name-hint" class="muted">Both books become a series and share one world.</p>
          {/if}
          <div class="btns">
            <button type="button" class="btn" onclick={oncancel}>Cancel</button>
            <button type="submit" class="btn pri" disabled={busy || !canNext}>Next</button>
          </div>
        </form>
      {/if}
    {:else if step === 'review' && preview}
      <form onsubmit={toConfirm}>
        <p data-lead tabindex="-1">These entries in “{bookTitle}” look like ones already in {target?.standalone ? `“${target.title}”` : target?.label}. Each stays separate unless you choose to merge it.</p>
        <p class="muted">Entries kept separate share a name; mentions of that name count for both.</p>
        <div class="matches">
          {#each preview.matches as m, i (`${m.incoming_id}-${m.series_id}-${i}`)}
            <fieldset data-match={m.incoming_id}>
              <legend>{m.incoming_name} ({m.entry_type})</legend>
              <label class="opt"><input type="radio" name={`merge-${i}`} checked={mergeOf(m.incoming_id) === null}
                onchange={() => (choices = setMerge(choices, m.incoming_id, null))} /> Keep separate</label>
              <label class="opt"><input type="radio" name={`merge-${i}`} checked={mergeOf(m.incoming_id) === m.series_id}
                onchange={() => (choices = setMerge(choices, m.incoming_id, m.series_id))} /> Merge into {m.series_name} ({m.entry_type})</label>
            </fieldset>
          {/each}
        </div>
        <div class="btns">
          <button type="button" class="btn" onclick={oncancel}>Cancel</button>
          <button type="button" class="btn" onclick={() => go('pick')}>Back</button>
          <button type="submit" class="btn pri">Next</button>
        </div>
      </form>
    {:else if step === 'confirm' && preview && target}
      <form onsubmit={join}>
        {#if target.standalone}
          <p data-lead tabindex="-1">“{bookTitle}” and “{target.title}” become the series “{name.trim()}”, sharing one world.</p>
        {:else}
          <p data-lead tabindex="-1">“{bookTitle}” joins the series “{target.label}”.</p>
        {/if}
        <p>
          {plural(preview.moving_entries, 'entry', 'entries')} of its world move in{#if merging > 0}; {plural(merging, 'entry', 'entries')} merge into ones already there{/if}.
        </p>
        {#if seriesOfOneName}<p class="warn">The series name “{seriesOfOneName}” will be removed.</p>{/if}
        <BackupNote {isWeb} />
        <div class="btns">
          <button type="button" class="btn" disabled={busy} onclick={oncancel}>Cancel</button>
          <button type="button" class="btn" disabled={busy} onclick={() => go(preview!.matches.length ? 'review' : 'pick')}>Back</button>
          <button type="submit" class="btn pri" disabled={busy}>Join</button>
        </div>
      </form>
    {/if}
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 50; background: rgb(0 0 0 / 40%); display: grid; place-items: center; padding: 1rem; }
  .dlg { background: var(--surface); color: var(--fg); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 2); padding: 1rem; max-width: 30rem; width: 100%; max-height: 90vh; overflow: auto; box-shadow: 0 8px 32px rgb(0 0 0 / 35%); }
  h3 { margin: 0 0 0.5rem; font-size: 1rem; }
  .dlg :global(p) { margin: 0 0 0.75rem; }
  fieldset { border: 1px solid var(--divider); border-radius: var(--radius); margin: 0 0 0.75rem; padding: 0.4rem 0.75rem 0.5rem; }
  legend { font-weight: 600; padding: 0 0.25rem; }
  .opt { display: block; margin: 0.25rem 0; }
  .field { display: block; font-size: 0.9rem; margin-bottom: 0.15rem; }
  input:not([type]) { width: 100%; box-sizing: border-box; margin-bottom: 0.25rem; }
  .muted { color: var(--muted); font-size: 0.85rem; }
  .warn { font-weight: 600; }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 0.75rem; border-radius: var(--radius); }
  .btns { display: flex; justify-content: flex-end; gap: 0.5rem; }
  .btn { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.8rem; cursor: pointer; }
  .pri { background: var(--accent); color: var(--bg); border-color: var(--accent); }
</style>
