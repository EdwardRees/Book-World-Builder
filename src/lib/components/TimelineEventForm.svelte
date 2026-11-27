<script lang="ts">
  /**
   * Create or edit one timeline event: title, summary, start and optional end date, optional linked `event` entry,
   * optional chapter, and participants. Plain labelled controls throughout (keyboard only works); participants are
   * added with the entry picker and removed with a button each.
   */
  import DateField from '$lib/components/DateField.svelte';
  import EntryPicker from '$lib/components/EntryPicker.svelte';
  import { chapterRefLabel } from '$lib/world';
  import type { CalendarRecord, EntrySummary, StoryDate, TimelineEvent, TimelineEventInput, WorldChapter } from '$lib/types';

  let {
    calendar,
    event,
    entries,
    chapters,
    error = null,
    onsave,
    oncancel
  }: {
    calendar: CalendarRecord;
    /** null creates a new event. */
    event: TimelineEvent | null;
    entries: EntrySummary[];
    chapters: WorldChapter[];
    error?: string | null;
    onsave: (input: TimelineEventInput) => void;
    oncancel: () => void;
  } = $props();

  const uid = $props.id();
  /* svelte-ignore state_referenced_locally */
  const start = event;
  let title = $state(start?.title ?? '');
  let summary = $state(start?.summary ?? '');
  let from = $state<StoryDate | null>(start?.start ?? null);
  let to = $state<StoryDate | null>(start?.end ?? null);
  let entryId = $state<string | null>(start?.entry?.id ?? null);
  let chapterId = $state(start?.chapter_id ?? '');
  let people = $state<string[]>((start?.participants ?? []).map((p) => p.id));
  let status = $state('');
  let local = $state<string | null>(null);

  const eventEntries = $derived(entries.filter((e) => e.type === 'event'));
  const nameOf = (id: string) => entries.find((e) => e.id === id)?.name ?? 'Unknown entry';
  const candidates = $derived(entries.filter((e) => !people.includes(e.id)));
  const multiBook = $derived(new Set(chapters.map((c) => c.book_id)).size > 1);

  function pickLinked(id: string | null) {
    entryId = id;
    if (id && !title.trim()) title = nameOf(id); // an unnamed event takes the entry's name
  }
  function addPerson(id: string | null) {
    if (!id || people.includes(id)) return;
    people = [...people, id];
    status = `${nameOf(id)} added as a participant.`;
  }
  function removePerson(id: string) {
    people = people.filter((p) => p !== id);
    status = `${nameOf(id)} removed.`;
    queueMicrotask(() => document.getElementById(`${uid}-title`)?.focus());
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    local = null;
    if (!title.trim()) { local = 'The event needs a title.'; return; }
    if (!from) { local = 'The event needs a start date. A year alone is enough.'; return; }
    onsave({
      calendar_id: calendar.id,
      title: title.trim(),
      summary: summary.trim() || null,
      start: from,
      end: to,
      entry_id: entryId,
      chapter_id: chapterId || null,
      participant_ids: people
    });
  }
  const shown = $derived(local ?? error);
</script>

<form class="evform" onsubmit={submit} aria-label={event ? `Edit event ${event.title}` : 'New event'}>
  <label>Title
    <input id="{uid}-title" bind:value={title} required maxlength="200" />
  </label>
  <label>Summary (optional)
    <textarea bind:value={summary} rows="3"></textarea>
  </label>
  <DateField label="Starts" {calendar} value={from} onchange={(d) => (from = d)} />
  <DateField label="Ends (optional)" {calendar} value={to} onchange={(d) => (to = d)} />
  <EntryPicker label="Linked event entry (optional)" entries={eventEntries} value={entryId} onchange={pickLinked} placeholder="None" />
  <label>Chapter that shows it (optional)
    <select bind:value={chapterId}>
      <option value="">No chapter</option>
      {#each chapters as c (c.id)}<option value={c.id}>{multiBook ? `${c.book_title}: ` : ''}{chapterRefLabel(c)}</option>{/each}
    </select>
  </label>

  <fieldset>
    <legend>Participants</legend>
    {#if people.length}
      <ul>
        {#each people as id (id)}
          <li><span>{nameOf(id)}</span>
            <button type="button" onclick={() => removePerson(id)} aria-label="Remove participant {nameOf(id)}">Remove</button></li>
        {/each}
      </ul>
    {:else}
      <p class="help">No participants yet.</p>
    {/if}
    <EntryPicker label="Add participant" entries={candidates} value={null} onchange={addPerson} placeholder="Choose an entry" />
  </fieldset>

  {#if shown}<p class="problem" role="alert">{shown}</p>{/if}
  <div class="actions">
    <button type="submit" class="primary">{event ? 'Save event' : 'Add event'}</button>
    <button type="button" onclick={oncancel}>Cancel</button>
  </div>
  <p class="sr-only" role="status" aria-live="polite">{status}</p>
</form>

<style>
  form.evform { display: flex; flex-direction: column; gap: calc(0.7rem * var(--density)); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); padding: calc(0.8rem * var(--density)); background: var(--surface); }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  fieldset { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); margin: 0; display: flex; flex-direction: column; gap: calc(0.4rem * var(--density)); }
  legend { font-size: 0.8rem; color: var(--muted); padding: 0 0.3rem; }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.25rem; }
  li { display: flex; gap: 0.5rem; align-items: center; }
  input, select, textarea { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; }
  textarea { resize: vertical; font-family: inherit; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.6rem; color: var(--fg); cursor: pointer; }
  button.primary { background: var(--accent-soft); }
  .actions { display: flex; gap: 0.5rem; }
  .help { margin: 0; font-size: 0.8rem; color: var(--muted); }
  .problem { margin: 0; font-size: 0.85rem; color: var(--danger, #b3261e); }
  .sr-only { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0; }
</style>
