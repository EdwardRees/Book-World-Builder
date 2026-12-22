<script lang="ts">
  import { goto } from '$app/navigation';
  import { data } from '$lib/data';
  import { manuscript } from '$lib/stores/manuscript.svelte';
  import CalendarEditor from '$lib/components/CalendarEditor.svelte';
  import EntryPicker from '$lib/components/EntryPicker.svelte';
  import TimelineAxis from '$lib/components/TimelineAxis.svelte';
  import TimelineEventForm from '$lib/components/TimelineEventForm.svelte';
  import { asOfMarkerDay, filterAsOf, groupEvents } from '$lib/timeline';
  import { LANE_MODES } from '$lib/timelineAxis';
  import type { LaneMode } from '$lib/timelineAxis';
  import { chapterRefLabel } from '$lib/world';
  import { tick, untrack } from 'svelte';
  import type { CalendarInput, CalendarRecord, EntrySummary, TimelineEvent, TimelineEventInput, WorldChapter } from '$lib/types';

  const worldId = $derived(manuscript.book?.world_id ?? null);

  let calendars = $state<CalendarRecord[]>([]);
  let entries = $state<EntrySummary[]>([]);
  let chapters = $state<WorldChapter[]>([]);
  let events = $state<TimelineEvent[]>([]);
  let calendarId = $state<string | null>(null);
  let filterEntry = $state<string | null>(null);
  let loaded = $state(false);
  let error = $state<string | null>(null);
  let status = $state('');

  /** null = closed, 'new' = add form, otherwise the event id being edited. */
  let editing = $state<string | null>(null);
  let formError = $state<string | null>(null);
  let confirmDelete = $state<string | null>(null);

  /** null = closed, 'new' = add form, otherwise the calendar id being edited. */
  let editingCal = $state<string | null>(null);
  let calError = $state<string | null>(null);
  let confirmCalDelete = $state<string | null>(null);

  /** The axis or the list: two views of the same filtered events, sharing the selection and the edit form. */
  let viewMode = $state<'axis' | 'list'>('axis');
  let laneMode = $state<LaneMode>('era');
  /** "As of chapter": null shows everything. */
  let asOfChapter = $state<string | null>(null);
  let hideUnanchored = $state(false);
  let selectedId = $state<string | null>(null);
  let detail: HTMLElement | undefined = $state();

  const calendar = $derived(calendars.find((c) => c.id === calendarId) ?? calendars[0] ?? null);
  const shown = $derived(filterAsOf(events, chapters, asOfChapter, hideUnanchored));
  const groups = $derived(groupEvents(shown));
  const selected = $derived(shown.find((e) => e.id === selectedId) ?? null);
  const chapterLabel = (id: string) => {
    const c = chapters.find((x) => x.id === id);
    return c ? chapterRefLabel(c) : 'Chapter';
  };
  const multiBook = $derived(new Set(chapters.map((c) => c.book_id)).size > 1);
  const markerDay = $derived(asOfMarkerDay(events, chapters, asOfChapter));
  const marker = $derived(markerDay === null || !asOfChapter ? null : { day: markerDay, label: `As of ${chapterLabel(asOfChapter)}` });
  const hiddenCount = $derived(events.length - shown.length);

  /** Enter or a click on an axis event: select it and bring its detail (with Edit and Delete) into focus. */
  async function openEvent(id: string) {
    selectedId = id;
    status = `Details for ${events.find((e) => e.id === id)?.title ?? 'event'} are below the axis.`;
    await tick();
    detail?.focus();
  }

  async function loadAll() {
    const w = worldId;
    if (!w) return;
    try {
      const loadedLists = await Promise.all([data.listCalendars(w), data.listEntries(w), data.listWorldChapters(w)]);
      if (worldId !== w) return; // another world was opened meanwhile
      [calendars, entries, chapters] = loadedLists;
      if (!calendarId || !calendars.some((c) => c.id === calendarId)) calendarId = calendars.find((c) => c.is_default)?.id ?? calendars[0]?.id ?? null;
      await loadEvents();
      loaded = true;
    } catch (e) {
      error = String(e);
    }
  }
  async function loadEvents() {
    if (!worldId || !calendar) return;
    events = await data.listTimeline(worldId, { calendarId: calendar.id, entryId: filterEntry });
  }
  // Another world: its filters, selection and open forms name the old world's entries, chapters and events.
  let timelineWorld: string | null = null;
  $effect(() => {
    const w = worldId;
    if (!w) return;
    untrack(() => {
      if (timelineWorld && timelineWorld !== w) {
        loaded = false; // no event reload for the old calendar until loadAll has the new world's
        filterEntry = null; asOfChapter = null; selectedId = null; editing = null; editingCal = null;
        confirmDelete = null; confirmCalDelete = null;
      }
      timelineWorld = w;
      void loadAll();
    });
  });
  // Reload when the calendar or the participant filter changes.
  $effect(() => {
    void calendarId; void filterEntry;
    if (loaded) void loadEvents().catch((e) => (error = String(e)));
  });

  async function saveEvent(input: TimelineEventInput) {
    if (!worldId) return;
    formError = null;
    try {
      const saved = editing === 'new' ? await data.createTimelineEvent(worldId, input) : await data.updateTimelineEvent(editing!, input);
      status = `Event “${saved.title}” saved.`;
      editing = null;
      await loadEvents();
    } catch (e) {
      formError = String(e);
    }
  }
  async function removeEvent(ev: TimelineEvent) {
    try {
      await data.deleteTimelineEvent(ev.id);
      confirmDelete = null;
      if (editing === ev.id) editing = null;
      if (selectedId === ev.id) selectedId = null;
      status = `Event “${ev.title}” deleted.`;
      await loadEvents();
    } catch (e) {
      error = String(e);
    }
  }

  async function saveCalendar(input: CalendarInput) {
    if (!worldId) return;
    calError = null;
    try {
      const saved = editingCal === 'new' ? await data.createCalendar(worldId, input) : await data.updateCalendar(editingCal!, input);
      status = `Calendar “${saved.name}” saved.`;
      editingCal = null;
      await loadAll();
    } catch (e) {
      calError = String(e);
    }
  }
  async function removeCalendar(c: CalendarRecord) {
    try {
      await data.deleteCalendar(c.id);
      confirmCalDelete = null;
      status = `Calendar “${c.name}” deleted.`;
      await loadAll();
    } catch (e) {
      error = String(e);
      confirmCalDelete = null;
    }
  }

  async function openChapter(id: string) {
    await manuscript.open(id);
    await goto('/write');
  }
  const entryHref = (id: string) => `/world?entry=${encodeURIComponent(id)}`;
</script>

<main>
  <div class="head">
    <h2>Timeline</h2>
    <button type="button" onclick={() => { editing = 'new'; formError = null; confirmDelete = null; }} aria-expanded={editing === 'new'} disabled={!calendar}>Add event</button>
  </div>
  <p class="lead">Events in story time, in the order they happen in your world. This is separate from the order of your chapters.</p>

  {#if error}<div class="err" role="alert">{error}</div>{/if}
  <p class="sr-only" role="status" aria-live="polite">{status}</p>

  {#if editing === 'new' && calendar}
    <TimelineEventForm {calendar} event={null} {entries} {chapters} error={formError} onsave={saveEvent} oncancel={() => (editing = null)} />
  {/if}

  <div class="filters">
    {#if calendars.length > 1}
      <label>Calendar
        <select bind:value={calendarId}>
          {#each calendars as c (c.id)}<option value={c.id}>{c.name}{c.is_default ? ' (default)' : ''}</option>{/each}
        </select>
      </label>
    {/if}
    <EntryPicker label="Only events involving" {entries} value={filterEntry} onchange={(id) => (filterEntry = id)} placeholder="Everyone" />
    <label>As of chapter
      <select bind:value={asOfChapter} aria-describedby="asof-help">
        <option value={null}>Everything</option>
        {#each chapters as c (c.id)}<option value={c.id}>{multiBook ? `${c.book_title}: ` : ''}{chapterRefLabel(c)}</option>{/each}
      </select>
    </label>
    {#if asOfChapter}
      <label class="check"><input type="checkbox" bind:checked={hideUnanchored} /> Hide events with no chapter</label>
    {/if}
    <div class="seg" role="group" aria-label="View">
      <button type="button" class:on={viewMode === 'axis'} aria-pressed={viewMode === 'axis'} onclick={() => (viewMode = 'axis')}>Axis</button>
      <button type="button" class:on={viewMode === 'list'} aria-pressed={viewMode === 'list'} onclick={() => (viewMode = 'list')}>List</button>
    </div>
    {#if viewMode === 'axis'}
      <label>Lanes
        <select bind:value={laneMode}>
          {#each LANE_MODES as m (m.value)}<option value={m.value}>{m.label}</option>{/each}
        </select>
      </label>
    {/if}
  </div>
  <p class="help" id="asof-help">“As of chapter” shows only events linked to that chapter or an earlier one in story order{asOfChapter ? (hideUnanchored ? ', and hides events with no chapter link' : '; events with no chapter link stay') : ''}.
    {#if asOfChapter}{hiddenCount} of {events.length} events hidden.{#if !marker} No event is linked to a chapter at or before this one, so there is no marker.{/if}{/if}</p>

  {#snippet eventRow(ev: TimelineEvent)}
    <div class="row">
      <div class="main">
        <strong>{ev.title}</strong>
        <p class="when">{ev.label}{ev.uncertain ? ' (imprecise)' : ''}</p>
        {#if ev.summary}<p class="sum">{ev.summary}</p>{/if}
        {#if ev.entry || ev.participants.length || ev.chapter_id}
          <p class="meta">
            {#if ev.entry}Entry: <a href={entryHref(ev.entry.id)}>{ev.entry.name}</a>. {/if}
            {#if ev.participants.length}With
              {#each ev.participants as p, i (p.id)}{i ? ', ' : ' '}<a href={entryHref(p.id)}>{p.name}</a>{/each}.
            {/if}
            {#if ev.chapter_id}<button type="button" class="linkbtn" onclick={() => openChapter(ev.chapter_id!)}>{chapterLabel(ev.chapter_id)}</button>{/if}
          </p>
        {/if}
      </div>
      <div class="btns">
        <button type="button" onclick={() => { editing = ev.id; selectedId = ev.id; formError = null; confirmDelete = null; }} aria-label="Edit {ev.title}">Edit</button>
        {#if confirmDelete === ev.id}
          <button type="button" onclick={() => removeEvent(ev)} aria-label="Confirm delete {ev.title}">Yes, delete</button>
          <button type="button" onclick={() => (confirmDelete = null)}>Cancel</button>
        {:else}
          <button type="button" onclick={() => (confirmDelete = ev.id)} aria-label="Delete {ev.title}">Delete…</button>
        {/if}
      </div>
    </div>
  {/snippet}

  {#if !loaded}
    <p class="empty">Loading…</p>
  {:else if events.length === 0}
    <p class="empty">{filterEntry ? 'No events involve that entry.' : 'No events yet. Add one with “Add event”.'}</p>
  {:else if shown.length === 0}
    <p class="empty">No events are linked to that chapter or an earlier one. Choose “Everything” or untick “Hide events with no chapter”.</p>
  {:else if viewMode === 'axis' && calendar}
    <TimelineAxis events={shown} {calendar} mode={laneMode} bind:selectedId {marker} onopen={openEvent} />
    <section class="detail" bind:this={detail} tabindex="-1" aria-label={selected ? `Details of ${selected.title}` : 'Event details'}>
      {#if selected}
        {#if editing === selected.id}
          <TimelineEventForm {calendar} event={selected} {entries} {chapters} error={formError} onsave={saveEvent} oncancel={() => (editing = null)} />
        {:else}
          {@render eventRow(selected)}
        {/if}
      {:else}
        <p class="empty">Choose an event on the axis (Enter or a click) to see its details here, or switch to the list.</p>
      {/if}
    </section>
  {:else}
    {#each groups as g, gi (g.heading)}
      <section aria-labelledby="g-{gi}">
        <h3 id="g-{gi}">{g.heading}</h3>
        <ul aria-label="Events in {g.heading}">
          {#each g.events as ev (ev.id)}
            <li class:selected={ev.id === selectedId} aria-current={ev.id === selectedId ? 'true' : undefined}>
              {#if editing === ev.id && calendar}
                <TimelineEventForm {calendar} event={ev} {entries} {chapters} error={formError} onsave={saveEvent} oncancel={() => (editing = null)} />
              {:else}
                {@render eventRow(ev)}
              {/if}
            </li>
          {/each}
        </ul>
      </section>
    {/each}
  {/if}

  <section class="cals" aria-labelledby="cal-h">
    <div class="head">
      <h3 id="cal-h">Calendars</h3>
      <button type="button" onclick={() => { editingCal = 'new'; calError = null; confirmCalDelete = null; }} aria-expanded={editingCal === 'new'}>New calendar</button>
    </div>
    {#if editingCal === 'new'}
      <CalendarEditor calendar={null} error={calError} onsave={saveCalendar} oncancel={() => (editingCal = null)} />
    {/if}
    <ul aria-label="Calendars">
      {#each calendars as c (c.id)}
        <li>
          {#if editingCal === c.id}
            <CalendarEditor calendar={c} error={calError} onsave={saveCalendar} oncancel={() => (editingCal = null)} />
          {:else}
            <div class="row">
              <div class="main">
                <strong>{c.name}</strong>{c.is_default ? ' (default)' : ''}
                <p class="when">{c.months.length} months, {c.months.reduce((n, m) => n + m.days, 0)} days
                  {#if c.eras.length}· eras: {c.eras.map((e) => e.name).join(', ')}{/if}</p>
              </div>
              <div class="btns">
                <button type="button" onclick={() => { editingCal = c.id; calError = null; confirmCalDelete = null; }} aria-label="Edit calendar {c.name}">Edit</button>
                {#if !c.is_default}
                  {#if confirmCalDelete === c.id}
                    <button type="button" onclick={() => removeCalendar(c)} aria-label="Confirm delete calendar {c.name}">Yes, delete</button>
                    <button type="button" onclick={() => (confirmCalDelete = null)}>Cancel</button>
                  {:else}
                    <button type="button" onclick={() => (confirmCalDelete = c.id)} aria-label="Delete calendar {c.name}">Delete…</button>
                  {/if}
                {/if}
              </div>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
</main>

<style>
  main { flex: 1; min-width: 0; overflow: auto; padding: 1.25rem 1.5rem; max-width: 70rem; display: flex; flex-direction: column; gap: 0.8rem; }
  .help { margin: 0; font-size: 0.8rem; color: var(--muted); }
  .filters label.check { flex-direction: row; align-items: center; gap: 0.4rem; }
  .seg { display: flex; }
  .seg button { border-radius: 0; }
  .seg button:first-child { border-radius: var(--radius) 0 0 var(--radius); }
  .seg button:last-child { border-radius: 0 var(--radius) var(--radius) 0; margin-left: -1px; }
  .seg button.on { background: var(--accent-soft); font-weight: 600; }
  li.selected { border-color: var(--accent); }
  .detail { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); padding: calc(0.5rem * var(--density)) calc(0.7rem * var(--density)); background: var(--surface); }
  .detail:focus-visible { outline: 3px solid var(--accent); }
  .head { display: flex; justify-content: space-between; align-items: center; }
  h2, h3 { margin: 0; }
  h2 { font-size: 1.2rem; }
  h3 { font-size: 1rem; margin-bottom: 0.3rem; }
  .lead { margin: 0; color: var(--muted); font-size: 0.9rem; }
  .filters { display: flex; flex-wrap: wrap; gap: 1rem; align-items: flex-end; }
  .filters label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.5rem; }
  li { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); padding: calc(0.5rem * var(--density)) calc(0.7rem * var(--density)); background: var(--surface); }
  .row { display: flex; justify-content: space-between; gap: 0.8rem; flex-wrap: wrap; }
  .main { min-width: 0; flex: 1 1 18rem; }
  .main p { margin: 0.15rem 0 0; }
  .when { font-size: 0.85rem; color: var(--muted); }
  .sum { font-size: 0.95rem; }
  .meta { font-size: 0.85rem; color: var(--muted); }
  .btns { display: flex; gap: 0.3rem; align-items: flex-start; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.6rem; color: var(--fg); cursor: pointer; }
  button:disabled { opacity: 0.45; cursor: default; }
  .linkbtn { border: none; background: none; padding: 0; text-decoration: underline; color: var(--accent); }
  .empty { color: var(--muted); }
  .cals { margin-top: 1rem; border-top: 1px solid var(--divider); padding-top: 0.8rem; }
  .err { background: #b3261e; color: #fff; padding: 0.5rem 1rem; border-radius: var(--radius); }
  .sr-only { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0; }
</style>
