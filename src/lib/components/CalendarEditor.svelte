<script lang="ts">
  /**
   * Edits one calendar: name, ordered months (name and days), optional weekday names and optional eras. Months and
   * eras have Add, Move up, Move down and Remove buttons, so everything works from the keyboard. Eras keep their
   * stable id (new eras have none; the backend assigns one), so renaming or reordering never moves a date.
   * The backend validates and may refuse (for example when a shorter month would orphan an event); it reports in `error`.
   */
  import { MONTHS_MOVED_PREFIX } from '$lib/types';
  import type { CalendarEra, CalendarInput, CalendarMonth, CalendarRecord } from '$lib/types';

  let {
    calendar,
    error = null,
    onsave,
    oncancel
  }: {
    /** null creates a new calendar. */
    calendar: CalendarRecord | null;
    error?: string | null;
    onsave: (input: CalendarInput) => void;
    oncancel: () => void;
  } = $props();

  const uid = $props.id();
  interface MonthRow extends CalendarMonth { rid: number }
  interface EraRow extends CalendarEra { rid: number }
  let seq = 0;
  /* svelte-ignore state_referenced_locally */
  const start = calendar;
  let name = $state(start?.name ?? '');
  let months = $state<MonthRow[]>((start?.months ?? [{ name: '', days: 30 }]).map((m) => ({ ...m, rid: seq++ })));
  let weekdays = $state((start?.weekdays ?? []).join('\n'));
  let eras = $state<EraRow[]>((start?.eras ?? []).map((e) => ({ ...e, rid: seq++ })));
  let makeDefault = $state(start?.is_default ?? false);
  let status = $state('');
  let local = $state<string | null>(null);

  function swap<T>(rows: T[], i: number, by: number): T[] {
    const j = i + by;
    if (j < 0 || j >= rows.length) return rows;
    const next = [...rows];
    [next[i], next[j]] = [next[j], next[i]];
    return next;
  }
  const focusLater = (id: string) => queueMicrotask(() => document.getElementById(id)?.focus());

  function addMonth() {
    months = [...months, { rid: seq++, name: '', days: 30 }];
    status = `Month ${months.length} added.`;
    focusLater(`${uid}-m-${months[months.length - 1].rid}`);
  }
  function removeMonth(i: number) {
    months = months.filter((_, k) => k !== i);
    status = `Month ${i + 1} removed.`;
    focusLater(months.length ? `${uid}-m-${months[Math.min(i, months.length - 1)].rid}` : `${uid}-addm`);
  }
  function moveMonth(i: number, by: number) {
    months = swap(months, i, by);
    status = `Month moved to position ${i + by + 1} of ${months.length}.`;
  }
  function addEra() {
    eras = [...eras, { rid: seq++, id: '', name: '', direction: 'up', offset: 0 }];
    status = `Era ${eras.length} added.`;
    focusLater(`${uid}-e-${eras[eras.length - 1].rid}`);
  }
  function removeEra(i: number) {
    eras = eras.filter((_, k) => k !== i);
    status = `Era ${i + 1} removed.`;
    focusLater(eras.length ? `${uid}-e-${eras[Math.min(i, eras.length - 1)].rid}` : `${uid}-adde`);
  }
  function moveEra(i: number, by: number) {
    eras = swap(eras, i, by);
    status = `Era moved to position ${i + by + 1} of ${eras.length}.`;
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    save(false);
  }
  /** `remap` keeps every stored date on its month (matched by name) when months were moved, inserted or removed. */
  function save(remap: boolean) {
    local = null;
    if (!name.trim()) { local = 'The calendar needs a name.'; return; }
    for (const [i, m] of months.entries()) {
      if (!m.name.trim()) { local = `Month ${i + 1} needs a name.`; return; }
      if (!Number.isInteger(Number(m.days)) || Number(m.days) < 1) { local = `${m.name.trim()} needs a whole number of days, at least 1.`; return; }
    }
    for (const [i, x] of eras.entries()) {
      if (!x.name.trim()) { local = `Era ${i + 1} needs a name.`; return; }
      if (!Number.isInteger(Number(x.offset))) { local = `${x.name.trim()} needs a whole-number offset.`; return; }
    }
    onsave({
      name: name.trim(),
      months: months.map((m) => ({ name: m.name.trim(), days: Number(m.days) })),
      weekdays: weekdays.split('\n').map((w) => w.trim()).filter(Boolean),
      eras: eras.map((x) => ({ id: x.id, name: x.name.trim(), direction: x.direction, offset: Number(x.offset) })),
      is_default: makeDefault,
      ...(remap ? { remap_dates: true } : {})
    });
  }
  const shown = $derived(local ?? error);
  /** The backend refused because stored dates would silently change month. */
  const askRemap = $derived(!local && !!error && error.includes(MONTHS_MOVED_PREFIX));
</script>

<form class="cal" onsubmit={submit} aria-label={calendar ? `Edit calendar ${calendar.name}` : 'New calendar'}>
  <label>Calendar name
    <input bind:value={name} required maxlength="100" />
  </label>

  <fieldset>
    <legend>Months, in order</legend>
    <ol>
      {#each months as m, i (m.rid)}
        <li>
          <input id="{uid}-m-{m.rid}" bind:value={m.name} maxlength="60" placeholder="Name" aria-label="Month {i + 1} name" />
          <input type="text" inputmode="numeric" bind:value={m.days} size="4" aria-label="Month {i + 1} days" />
          <span class="unit">days</span>
          <button type="button" onclick={() => moveMonth(i, -1)} disabled={i === 0} aria-label="Move month {i + 1} up">↑</button>
          <button type="button" onclick={() => moveMonth(i, 1)} disabled={i === months.length - 1} aria-label="Move month {i + 1} down">↓</button>
          <button type="button" onclick={() => removeMonth(i)} disabled={months.length === 1} aria-label="Remove month {i + 1}">Remove</button>
        </li>
      {/each}
    </ol>
    <div><button type="button" id="{uid}-addm" onclick={addMonth}>Add month</button></div>
    <p class="help">Dates refer to months by position. If you reorder, insert or remove months that stored dates use, saving is refused until you choose to move those dates with their months (matched by name). Renaming a month without moving it is always safe; do a rename and a move in two saves.</p>
  </fieldset>

  <label>Weekday names (optional, one per line)
    <textarea bind:value={weekdays} rows="3"></textarea>
  </label>

  <fieldset>
    <legend>Eras (optional)</legend>
    <p class="help">An era counts its own years. Up eras count forward from the offset (Third Age year 1 is offset + 1); down eras count backward (like BCE). Eras on one calendar share a single year line, so their events sort correctly.</p>
    {#if eras.length}
      <ol>
        {#each eras as x, i (x.rid)}
          <li>
            <input id="{uid}-e-{x.rid}" bind:value={x.name} maxlength="60" placeholder="Name, e.g. Third Age" aria-label="Era {i + 1} name" />
            <select bind:value={x.direction} aria-label="Era {i + 1} direction">
              <option value="up">Counts up</option>
              <option value="down">Counts down</option>
            </select>
            <label class="inline">Offset
              <input type="text" inputmode="numeric" bind:value={x.offset} size="7" aria-label="Era {i + 1} offset" />
            </label>
            <button type="button" onclick={() => moveEra(i, -1)} disabled={i === 0} aria-label="Move era {i + 1} up">↑</button>
            <button type="button" onclick={() => moveEra(i, 1)} disabled={i === eras.length - 1} aria-label="Move era {i + 1} down">↓</button>
            <button type="button" onclick={() => removeEra(i)} aria-label="Remove era {i + 1}">Remove</button>
          </li>
        {/each}
      </ol>
    {/if}
    <div><button type="button" id="{uid}-adde" onclick={addEra}>Add era</button></div>
  </fieldset>

  <label class="check"><input type="checkbox" bind:checked={makeDefault} disabled={start?.is_default} />
    Default calendar{start?.is_default ? ' (choose another calendar as the default to change this)' : ''}</label>

  {#if shown}<p class="problem" role="alert">{shown}</p>{/if}
  <div class="actions">
    <button type="submit" class="primary">{calendar ? 'Save calendar' : 'Add calendar'}</button>
    {#if askRemap}<button type="button" onclick={() => save(true)}>Move dates with their months and save</button>{/if}
    <button type="button" onclick={oncancel}>Cancel</button>
  </div>
  <p class="sr-only" role="status" aria-live="polite">{status}</p>
</form>

<style>
  form.cal { display: flex; flex-direction: column; gap: calc(0.7rem * var(--density)); border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); padding: calc(0.8rem * var(--density)); background: var(--surface); }
  label { display: flex; flex-direction: column; gap: 0.2rem; font-size: 0.8rem; color: var(--muted); }
  label.check, label.inline { flex-direction: row; align-items: center; gap: 0.4rem; }
  fieldset { border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); margin: 0; display: flex; flex-direction: column; gap: calc(0.4rem * var(--density)); }
  legend { font-size: 0.8rem; color: var(--muted); padding: 0 0.3rem; }
  ol { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.35rem; }
  li { display: flex; flex-wrap: wrap; gap: 0.3rem; align-items: center; }
  .unit { font-size: 0.8rem; color: var(--muted); }
  input:not([type='checkbox']), select, textarea { background: var(--bg); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.35rem 0.5rem; color: var(--fg); font-size: 0.95rem; }
  button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.6rem; color: var(--fg); cursor: pointer; }
  button.primary { background: var(--accent-soft); }
  button:disabled { opacity: 0.45; cursor: default; }
  .actions { display: flex; gap: 0.5rem; }
  .help { margin: 0; font-size: 0.8rem; color: var(--muted); }
  .problem { margin: 0; font-size: 0.85rem; color: var(--danger, #b3261e); }
  .sr-only { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0; }
</style>
