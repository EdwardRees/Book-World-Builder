<script lang="ts">
  /**
   * A story-time date input for a calendar: era (when the calendar has eras), year, and an optional month and day.
   * Year-only is fine. Everything is a plain labelled control, so it is fully keyboard operable. Calls onchange with
   * the date, or null when emptied; nothing is emitted while the input has a problem (the message says which).
   * The backend checks the date again; this only gives early feedback.
   */
  import type { CalendarRecord, StoryDate } from '$lib/types';

  let {
    label,
    calendar,
    value,
    onchange
  }: {
    label: string;
    calendar: Pick<CalendarRecord, 'months' | 'eras'>;
    value: StoryDate | null;
    onchange: (d: StoryDate | null) => void;
  } = $props();

  const uid = $props.id();
  let era = $state('');
  let yearText = $state('');
  let month = $state('');
  let dayText = $state('');
  let problem = $state<string | null>(null);

  // Follow outside changes (another event picked, reload, a rejected save).
  $effect(() => {
    era = value?.era ?? '';
    yearText = value ? String(value.year) : '';
    month = value?.month ? String(value.month) : '';
    dayText = value?.day ? String(value.day) : '';
    problem = null;
  });

  const monthInfo = $derived(month ? calendar.months[Number(month) - 1] : undefined);

  function commit() {
    const y = yearText.trim();
    if (y === '') {
      if (month || dayText.trim()) { problem = 'Enter a year, or clear the month and day.'; return; }
      problem = null;
      onchange(null);
      return;
    }
    const year = Number(y);
    if (!Number.isInteger(year)) { problem = 'The year must be a whole number.'; return; }
    if (era && year < 1) { problem = 'Years inside an era start at 1.'; return; }
    const m = month ? Number(month) : null;
    let day: number | null = null;
    if (m != null && dayText.trim() !== '') {
      day = Number(dayText);
      const max = monthInfo?.days ?? 0;
      if (!Number.isInteger(day) || day < 1 || day > max) {
        problem = `${monthInfo?.name ?? 'This month'} has ${max} days.`;
        return;
      }
    }
    problem = null;
    onchange({ era: era || null, year, month: m, day });
  }

  function monthChanged() {
    if (!month) dayText = '';
    commit();
  }
</script>

<fieldset class="date">
  <legend>{label}</legend>
  <div class="row">
    {#if calendar.eras.length}
      <label>Era
        <select bind:value={era} onchange={commit}>
          <option value="">No era</option>
          {#each calendar.eras as e (e.id)}<option value={e.id}>{e.name}</option>{/each}
        </select>
      </label>
    {/if}
    <label>Year
      <input type="text" inputmode="numeric" bind:value={yearText} onchange={commit} size="8"
             aria-describedby={problem ? `${uid}-p` : undefined} aria-invalid={problem ? 'true' : undefined} />
    </label>
    <label>Month (optional)
      <select bind:value={month} onchange={monthChanged}>
        <option value="">Not known</option>
        {#each calendar.months as m, i (i)}<option value={String(i + 1)}>{m.name}</option>{/each}
      </select>
    </label>
    <label>Day (optional)
      <input type="text" inputmode="numeric" bind:value={dayText} onchange={commit} size="4" disabled={!month}
             aria-describedby={problem ? `${uid}-p` : undefined} />
    </label>
  </div>
  {#if problem}<p id="{uid}-p" class="problem" role="alert">{problem}</p>{/if}
</fieldset>

<style>
  fieldset.date { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); margin: 0; padding: calc(0.4rem * var(--density)) calc(0.6rem * var(--density)) calc(0.6rem * var(--density)); }
  legend { font-size: 0.8rem; color: var(--muted); padding: 0 0.3rem; }
  .row { display: flex; flex-wrap: wrap; gap: 0.6rem; align-items: flex-end; }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  input, select { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; }
  input:disabled { opacity: 0.5; }
  .problem { margin: 0.3rem 0 0; font-size: 0.85rem; color: var(--danger, #b3261e); }
</style>
