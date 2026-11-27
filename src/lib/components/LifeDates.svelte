<script lang="ts">
  /**
   * Structured birth and death for a character, kept beside the free-text Born and Died fields (which stay as they
   * are). Shows the age at death and the age as of any timeline event, as a range when a date is imprecise.
   */
  import { data } from '$lib/data';
  import DateField from '$lib/components/DateField.svelte';
  import type { AgeInfo, CalendarRecord, LifeDates, StoryDate, TimelineEvent } from '$lib/types';

  let {
    entryId,
    worldId,
    onchanged
  }: {
    entryId: string;
    worldId: string;
    /** Called after the dates were saved (the entry's fields changed). */
    onchanged: () => void;
  } = $props();

  const uid = $props.id();
  let calendars = $state<CalendarRecord[]>([]);
  let life = $state<LifeDates>({ born: null, died: null });
  let events = $state<TimelineEvent[]>([]);
  let asOfId = $state('');
  let asOfAge = $state<AgeInfo | null>(null);
  let deathAge = $state<AgeInfo | null>(null);
  let error = $state<string | null>(null);
  let ready = $state(false);

  /** Edits stay in the calendar the stored dates use; a character without dates uses the default. */
  const calendar = $derived(
    calendars.find((c) => c.id === (life.born?.calendar_id ?? life.died?.calendar_id)) ?? calendars.find((c) => c.is_default) ?? calendars[0] ?? null
  );
  const asOfEvent = $derived(events.find((e) => e.id === asOfId) ?? null);

  async function load() {
    try {
      [calendars, life] = await Promise.all([data.listCalendars(worldId), data.getLifeDates(entryId)]);
      // Events of every calendar: an age can be worked out across calendars (marked approximate when they differ).
      events = (await Promise.all(calendars.map((c) => data.listTimeline(worldId, { calendarId: c.id })))).flat();
      ready = true;
      await refreshAges();
    } catch (e) {
      error = String(e);
    }
  }
  $effect(() => { void entryId; void load(); });

  async function refreshAges() {
    deathAge = null;
    asOfAge = null;
    try {
      if (life.born && life.died) deathAge = await data.entryAge(entryId, life.died.date, life.died.calendar_id);
      if (life.born && asOfEvent) asOfAge = await data.entryAge(entryId, asOfEvent.start, asOfEvent.calendar_id);
    } catch (e) {
      error = String(e);
    }
  }
  $effect(() => { void asOfId; if (ready) void refreshAges(); });

  async function save(born: StoryDate | null, died: StoryDate | null) {
    error = null;
    try {
      life = await data.setLifeDates(entryId, born, died, calendar?.id ?? null);
      await refreshAges();
      onchanged();
    } catch (e) {
      error = String(e);
      try { life = await data.getLifeDates(entryId); } catch {}
    }
  }

  const approx = (a: AgeInfo) => (a.approx ? ' (approx.)' : '');
  const ageSentence = (a: AgeInfo | null) =>
    !a ? '' : a.status === 'unknown' ? 'age unknown.' : a.status === 'before_birth' ? 'Not yet born at that time.' : a.status === 'after_death' ? `Died aged ${a.text}${approx(a)}.` : `Aged ${a.text}${approx(a)}.`;
  const calendarName = (id: string) => calendars.find((c) => c.id === id)?.name ?? '';
</script>

{#if ready && calendar}
  <fieldset class="life">
    <legend>Birth and death dates</legend>
    <p class="help">Structured dates in the calendar “{calendar.name}”, used to work out ages. The free-text Born and Died fields above are kept as they are.</p>
    <DateField label="Born" {calendar} value={life.born?.date ?? null} onchange={(d) => save(d, life.died?.date ?? null)} />
    <DateField label="Died (leave empty while alive)" {calendar} value={life.died?.date ?? null} onchange={(d) => save(life.born?.date ?? null, d)} />
    {#if error}<p class="problem" role="alert">{error}</p>{/if}
    {#if life.born}
      <p class="age" role="status">
        {#if deathAge}Age at death: {deathAge.status === 'unknown' ? 'unknown' : deathAge.text}{approx(deathAge)}.{:else if life.born && !life.died}Born {life.born.label}.{/if}
      </p>
      {#if deathAge?.note}<p class="hint">{deathAge.note}</p>{/if}
      {#if events.length}
        <label class="asof" for="{uid}-asof">Age as of an event
          <select id="{uid}-asof" bind:value={asOfId}>
            <option value="">Choose an event</option>
            {#each events as ev (ev.id)}<option value={ev.id}>{ev.title} ({ev.label}{calendars.length > 1 ? `, ${calendarName(ev.calendar_id)}` : ''})</option>{/each}
          </select>
        </label>
        {#if asOfEvent}
          <p class="age" role="status">At “{asOfEvent.title}”: {ageSentence(asOfAge) || 'age unknown.'}</p>
          {#if asOfAge?.note}<p class="hint">{asOfAge.note}</p>{/if}
        {/if}
      {/if}
    {/if}
  </fieldset>
{/if}

<style>
  fieldset.life { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); display: flex; flex-direction: column; gap: calc(0.5rem * var(--density)); margin: 0; }
  legend { font-size: 0.85rem; padding: 0 0.4rem; }
  .help { margin: 0; font-size: 0.8rem; color: var(--muted); }
  .age { margin: 0; font-size: 0.9rem; }
  .hint { margin: 0; font-size: 0.8rem; color: var(--muted); }
  .asof { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; }
  .problem { margin: 0; font-size: 0.85rem; color: var(--danger, #b3261e); }
</style>
