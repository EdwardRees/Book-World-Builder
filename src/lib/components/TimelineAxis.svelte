<script lang="ts">
  /**
   * The visual time axis: events placed by their day on one calendar's shared year line, grouped into lanes, with era
   * bands, year or month ticks and an optional "as of chapter" marker. It draws what `$lib/timelineAxis` lays out and
   * owns only the view (pan and zoom) and focus. Every mouse action has a key or a button:
   *   Left/Right  previous / next event in time order      Home/End  first / last event
   *   + and -     zoom (0 or Fit shows everything)          Shift+Left/Right  pan
   *   Enter or Space (or a click) on an event opens it.     Drag the background, or Ctrl+wheel, to pan and zoom.
   * Events are real buttons with one tab stop (roving), so Tab leaves the axis for the list below.
   */
  import { tick, untrack } from 'svelte';
  import type { CalendarRecord, TimelineEvent } from '$lib/types';
  import {
    ROW_HEIGHT, ZOOM_STEP, labelWidth, axisTicks, ensureVisible, eventExtent, fitView, laneEvents, layoutLanes, panView, placeBands, scaleLabel, stepForKey, stepId, toX, zoomView
  } from '$lib/timelineAxis';
  import type { AxisView, LaneMode } from '$lib/timelineAxis';

  let {
    events,
    calendar,
    mode,
    selectedId = $bindable(null),
    marker = null,
    onopen
  }: {
    /** In time order, already filtered. */
    events: TimelineEvent[];
    calendar: CalendarRecord;
    mode: LaneMode;
    /** The event shown in the detail below and focused on the axis. */
    selectedId?: string | null;
    /** A vertical "now" line (day index in this calendar) with its label. */
    marker?: { day: number; label: string } | null;
    /** Enter, Space or a click on an event. */
    onopen: (id: string) => void;
  } = $props();

  const uid = $props.id();
  let stage: HTMLDivElement | undefined = $state();
  let measured = $state(0);
  // jsdom and a not-yet-laid-out stage report 0: use a sensible width so the maths stays finite.
  const width = $derived(measured > 0 ? measured : 800);
  let view = $state<AxisView>({ start: 0, ppd: 1 });
  let status = $state('');
  let userMoved = false;
  let fitted = { cal: '', width: 0 };

  const ids = $derived(events.map((e) => e.id));
  const byId = $derived(new Map(events.map((e) => [e.id, e])));
  const activeId = $derived(selectedId && byId.has(selectedId) ? selectedId : (ids[0] ?? null));
  const laid = $derived(layoutLanes(laneEvents(events, mode, calendar.eras), view));
  const ticks = $derived(axisTicks(view, width, calendar.months, calendar.eras));
  const bands = $derived(placeBands(calendar.eras, calendar.months, view, width));
  const scale = $derived(scaleLabel(view, calendar.months));
  const markerX = $derived(marker ? toX(view, marker.day) : null);

  function fit() {
    const ext = eventExtent(events);
    const m = marker?.day;
    const [a, b] = ext ? [m === undefined ? ext[0] : Math.min(ext[0], m), m === undefined ? ext[1] : Math.max(ext[1], m + 1)] : [0, 1];
    view = fitView(a, b, width);
    userMoved = false;
    status = `Showing everything, ${scale}.`;
  }
  // Fit when the calendar changes, and once more when the real width is first known (unless someone already moved it).
  $effect(() => {
    const cal = calendar.id, w = measured, has = events.length > 0;
    untrack(() => {
      if (!has) return;
      if (fitted.cal !== cal || (fitted.width === 0 && w > 0 && !userMoved)) {
        fit();
        fitted = { cal, width: w };
      }
    });
  });

  function zoomBy(f: number, anchorX = width / 2) {
    userMoved = true;
    view = zoomView(view, f, anchorX);
    status = `Zoom ${scale}.`;
  }
  function pan(dx: number) {
    userMoved = true;
    view = panView(view, dx);
  }

  async function go(id: string | null) {
    const e = id ? byId.get(id) : null;
    if (!id || !e) return;
    selectedId = id;
    userMoved = true;
    view = ensureVisible(view, width, e.from_day, e.to_day);
    status = `${e.title}, ${e.label}. Event ${ids.indexOf(id) + 1} of ${ids.length}.`;
    await tick();
    // The first occurrence (an event can sit in several lanes in participant mode).
    [...(stage?.querySelectorAll<HTMLElement>('[data-ev]') ?? [])].find((el) => el.dataset.ev === id)?.focus();
  }

  function key(ev: KeyboardEvent) {
    if (ev.ctrlKey || ev.metaKey || ev.altKey) return;
    const step = stepForKey(ev.key);
    if (ev.shiftKey && step && (ev.key === 'ArrowLeft' || ev.key === 'ArrowRight')) {
      ev.preventDefault();
      pan((ev.key === 'ArrowLeft' ? 1 : -1) * width * 0.25);
    } else if (step) {
      ev.preventDefault();
      const from = (ev.target as Element | null)?.closest?.('[data-ev]')?.getAttribute('data-ev') ?? selectedId;
      void go(stepId(ids, from, step));
    } else if (ev.key === '+' || ev.key === '=') {
      ev.preventDefault();
      zoomBy(ZOOM_STEP);
    } else if (ev.key === '-' || ev.key === '_') {
      ev.preventDefault();
      zoomBy(1 / ZOOM_STEP);
    } else if (ev.key === '0') {
      ev.preventDefault();
      fit();
    }
  }

  // ---- pointer: drag the background to pan; Ctrl/Cmd + wheel zooms, a sideways wheel pans ----
  let drag: { x: number; start: AxisView; pointer: number } | null = null;
  function down(ev: PointerEvent) {
    if (ev.button !== 0 || (ev.target as Element).closest('button')) return;
    stage!.setPointerCapture?.(ev.pointerId);
    drag = { x: ev.clientX, start: view, pointer: ev.pointerId };
  }
  function move(ev: PointerEvent) {
    if (!drag || ev.pointerId !== drag.pointer) return;
    if (Math.abs(ev.clientX - drag.x) >= 3) {
      userMoved = true;
      view = panView(drag.start, ev.clientX - drag.x);
    }
  }
  function up() { drag = null; }
  function wheel(ev: WheelEvent) {
    if (ev.ctrlKey || ev.metaKey) {
      ev.preventDefault();
      zoomBy(ev.deltaY < 0 ? 1.15 : 1 / 1.15, ev.clientX - stage!.getBoundingClientRect().left);
    } else if (ev.deltaX !== 0 || ev.shiftKey) {
      ev.preventDefault();
      pan(-(ev.deltaX || ev.deltaY));
    }
  }
  $effect(() => {
    const el = stage;
    if (!el) return;
    el.addEventListener('wheel', wheel, { passive: false });
    return () => el.removeEventListener('wheel', wheel);
  });

  const label = (e: TimelineEvent) => `${e.title}. ${e.label}${e.uncertain ? ' (imprecise date)' : ''}${e.end ? ' (a span)' : ''}`;
</script>

<div class="axis">
  <div class="toolbar" role="group" aria-label="Time axis zoom">
    <button type="button" onclick={() => zoomBy(1 / ZOOM_STEP)} aria-label="Zoom out">−</button>
    <span class="scale" aria-live="off">{scale}</span>
    <button type="button" onclick={() => zoomBy(ZOOM_STEP)} aria-label="Zoom in">+</button>
    <button type="button" onclick={fit}>Fit all</button>
    <button type="button" onclick={() => pan(width * 0.25)} aria-label="Pan earlier">←</button>
    <button type="button" onclick={() => pan(-width * 0.25)} aria-label="Pan later">→</button>
  </div>
  <p class="help" id="{uid}-help">Left and Right arrows move between events in time order, Home and End go to the first and last, + and − zoom, 0 fits everything, Shift with an arrow pans. Enter opens the event. The list below shows the same events.</p>

  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div bind:this={stage} bind:clientWidth={measured} class="stage" role="group" aria-label="Events on a time axis, {laid.length} {laid.length === 1 ? 'lane' : 'lanes'}" aria-describedby="{uid}-help"
       onkeydown={key} onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up}>
    <div class="bands" aria-hidden="true">
      {#each bands as b (b.id)}
        <span class="band" style="left:{b.x0}px; width:{Math.max(b.x1 - b.x0, 0)}px" title={b.name}><span class="bl">{b.name}</span></span>
      {/each}
    </div>
    <div class="ticks" aria-hidden="true">
      {#each ticks as t (t.day)}
        <span class="tick" class:major={t.major} style="left:{t.x}px"><span class="tl">{t.label}</span></span>
      {/each}
    </div>
    <div class="lanes">
      <div class="grid" aria-hidden="true">
        {#each ticks as t (t.day)}<span class="gl" class:major={t.major} style="left:{t.x}px"></span>{/each}
      </div>
      {#if marker && markerX !== null && markerX >= 0 && markerX <= width}
        <div class="marker" style="left:{markerX}px" aria-hidden="true"><span class="mlabel">{marker.label}</span></div>
      {/if}
      {#each laid as lane (lane.key)}
        <section class="lane" aria-label="Lane: {lane.label}">
          <h4>{lane.label}</h4>
          <div class="track" style="height:{lane.rows * ROW_HEIGHT}px">
            {#each lane.items as it (it.event.id)}
              <!-- Off-screen events are not drawn, except the one that holds the tab stop (so focus is never lost). -->
              {#if it.event.id === activeId || (it.x + Math.max(it.w, 240) > -50 && it.x < width + 50)}
                <button type="button" class="ev" class:range={it.range} class:uncertain={it.event.uncertain} class:sel={it.event.id === selectedId}
                        data-ev={it.event.id} tabindex={it.primary && it.event.id === activeId ? 0 : -1} aria-current={it.event.id === selectedId ? 'true' : undefined}
                        aria-label={label(it.event)}
                        style="left:{it.x}px; top:{it.row * ROW_HEIGHT}px; width:{Math.max(it.w, labelWidth(it.event.title), 24)}px"
                        onclick={() => { selectedId = it.event.id; onopen(it.event.id); }}>
                  <span class="shape" style="width:{it.w}px"></span>
                  <span class="name">{it.event.title}</span>
                </button>
              {/if}
            {/each}
          </div>
        </section>
      {/each}
    </div>
  </div>
  <p class="sr-only" role="status" aria-live="polite">{status}</p>
</div>

<style>
  .axis { display: flex; flex-direction: column; gap: 0.4rem; }
  .toolbar { display: flex; flex-wrap: wrap; gap: 0.25rem; align-items: center; }
  .toolbar button { background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 0.3rem 0.7rem; cursor: pointer; color: var(--fg); min-width: 2rem; }
  .toolbar button:hover { background: var(--hover); }
  .scale { font-size: 0.8rem; color: var(--muted); min-width: 6.5rem; text-align: center; }
  .help { margin: 0; font-size: 0.8rem; color: var(--muted); }
  .stage { position: relative; overflow: hidden; border: 1px solid var(--divider); border-radius: calc(var(--radius) * 1.5); background: var(--surface); cursor: grab; touch-action: pan-y; user-select: none; }
  .bands, .ticks { position: relative; height: 1.5rem; border-bottom: 1px solid var(--divider); overflow: hidden; }
  .band { position: absolute; top: 0; bottom: 0; background: var(--accent-soft); border-right: 1px solid var(--border); overflow: hidden; }
  .band:nth-child(even) { filter: brightness(0.95); }
  .bl { position: absolute; left: 0.4rem; top: 0.2rem; font-size: 0.75rem; font-weight: 600; white-space: nowrap; }
  .tick { position: absolute; top: 0; bottom: 0; border-left: 1px solid var(--border); }
  .tick.major { border-left-color: var(--muted); }
  .tl { position: absolute; left: 0.3rem; top: 0.2rem; font-size: 0.72rem; color: var(--muted); white-space: nowrap; }
  .lanes { position: relative; padding-bottom: 0.4rem; }
  .grid { position: absolute; inset: 0; pointer-events: none; }
  .gl { position: absolute; top: 0; bottom: 0; border-left: 1px dotted var(--divider); }
  .gl.major { border-left-style: solid; }
  .marker { position: absolute; top: 0; bottom: 0; border-left: 2px solid var(--accent); pointer-events: none; z-index: 2; }
  .mlabel { position: absolute; top: 0; left: 0.25rem; background: var(--accent); color: var(--bg); font-size: 0.72rem; padding: 0 0.35rem; border-radius: 3px; white-space: nowrap; }
  .lane h4 { margin: 0.35rem 0 0.15rem 0.5rem; font-size: 0.78rem; color: var(--muted); position: relative; z-index: 1; }
  .track { position: relative; }
  .ev { position: absolute; height: 28px; padding: 0; background: none; border: none; text-align: left; cursor: pointer; color: var(--fg); overflow: visible; border-radius: 4px; }
  .shape { display: block; height: 9px; margin-top: 2px; background: var(--accent); border: 1px solid var(--accent); border-radius: 5px; box-sizing: border-box; min-width: 10px; }
  .ev:not(.range) .shape { width: 10px !important; transform: rotate(45deg) scale(0.85); border-radius: 2px; }
  .ev.uncertain .shape { background: repeating-linear-gradient(135deg, var(--accent-soft) 0 4px, transparent 4px 8px); border-style: dashed; }
  .name { display: block; font-size: 0.78rem; line-height: 1.1; margin-top: 3px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 240px; }
  .ev.sel .name { font-weight: 700; text-decoration: underline; }
  .ev.sel .shape { outline: 2px solid var(--fg); outline-offset: 1px; }
  .ev:focus-visible { outline: 3px solid var(--accent); outline-offset: 2px; }
  .sr-only { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0; }
</style>
