// Pure layout for the visual time axis on the Timeline page: the 1-D view (pan and zoom), tick marks, era bands, lanes
// and the simple row packing that keeps labels from overlapping. No Svelte, no data layer.
//
// Positions are *day indexes* computed by the backend (`from_day`, `to_day` on each event: absolute year times days per
// year plus days elapsed, in one calendar), so this module does no calendar arithmetic on dates. It only needs the
// calendar's month lengths (to place month ticks) and eras (to label years and draw bands). The view is `{ start, ppd }`:
// the day at the left edge and pixels per day. Everything stays in JS doubles and x is `(day - start) * ppd`, so large
// worlds (years in the millions) keep their precision; the 2-D board `View` is deliberately not used because it zooms
// both axes (labels would shrink) and clamps to +-100000.
import { clamp } from './boards';
import type { CalendarEra, CalendarMonth, TimelineEvent } from './types';

export interface AxisView { start: number; ppd: number }
export const MIN_PPD = 1e-12;
export const MAX_PPD = 2000;
/** Zoom step for the buttons and the +/- keys. */
export const ZOOM_STEP = 1.5;

const finite = (v: number, fallback: number) => (Number.isFinite(v) ? v : fallback);

export const daysPerYear = (months: CalendarMonth[]) => Math.max(1, months.reduce((n, m) => n + m.days, 0));
export const toX = (v: AxisView, day: number) => (day - v.start) * v.ppd;
export const toDay = (v: AxisView, x: number) => v.start + x / v.ppd;

/** The view that shows `[from, to)` across `width` pixels with a margin. An empty or unsized range gets a day-sized zoom. */
export function fitView(from: number, to: number, width: number, margin = 32): AxisView {
  const span = Math.max(to - from, 1);
  const usable = Math.max(width - 2 * margin, 40);
  const ppd = clamp(usable / span, MIN_PPD, MAX_PPD);
  return { start: from - margin / ppd, ppd };
}

/** Zoom by `factor` keeping the day under pixel `anchorX` where it is. */
export function zoomView(v: AxisView, factor: number, anchorX: number): AxisView {
  const day = toDay(v, anchorX);
  const ppd = clamp(finite(v.ppd * factor, v.ppd), MIN_PPD, MAX_PPD);
  return { start: day - anchorX / ppd, ppd };
}

/** Moves the view by pixels (positive dx drags the content right, so the start day moves earlier). */
export const panView = (v: AxisView, dx: number): AxisView => ({ start: v.start - dx / v.ppd, ppd: v.ppd });

/** Pans just enough to bring `[from, to)` inside the visible width (centres it when it does not fit). */
export function ensureVisible(v: AxisView, width: number, from: number, to: number, margin = 48): AxisView {
  const x0 = toX(v, from), x1 = toX(v, to);
  if (x1 - x0 > width - 2 * margin) return { start: from - (width / 2 - (x1 - x0) / 2) / v.ppd, ppd: v.ppd };
  if (x0 < margin) return panView(v, margin - x0);
  if (x1 > width - margin) return panView(v, width - margin - x1);
  return v;
}

// ---- eras ----

/** An era's stretch of the shared year line in whole absolute years; null is open on that side. */
export interface EraBand { id: string; name: string; fromYear: number | null; toYear: number | null }

/**
 * Era bands on the year line. The model has no era end dates, so this is the documented rule: an up era begins at
 * `offset + 1` and runs until the next up era begins; a down era ends at `offset` (its year 1 is `offset - 1`) and runs
 * back to where the next-earlier down era ends. The outermost eras are open-ended.
 */
export function eraBands(eras: CalendarEra[]): EraBand[] {
  const up = eras.filter((e) => e.direction === 'up').sort((a, b) => a.offset - b.offset);
  const down = eras.filter((e) => e.direction === 'down').sort((a, b) => a.offset - b.offset);
  const bands: EraBand[] = [];
  down.forEach((e, i) => bands.push({ id: e.id, name: e.name, fromYear: i === 0 ? null : down[i - 1].offset, toYear: e.offset }));
  up.forEach((e, i) => bands.push({ id: e.id, name: e.name, fromYear: e.offset + 1, toYear: i === up.length - 1 ? null : up[i + 1].offset + 1 }));
  return bands.sort((a, b) => (a.fromYear ?? -Infinity) - (b.fromYear ?? -Infinity));
}

/** "3019 Third Age" for an absolute year, from the era band that holds it; the bare number when no era does. */
export function yearLabel(eras: CalendarEra[], absYear: number): string {
  const band = eraBands(eras).find((b) => (b.fromYear === null || absYear >= b.fromYear) && (b.toYear === null || absYear < b.toYear));
  const era = band && eras.find((e) => e.id === band.id);
  if (!era) return String(absYear);
  const n = era.direction === 'up' ? absYear - era.offset : era.offset - absYear;
  return `${n} ${era.name}`;
}

export interface PlacedBand { id: string; name: string; x0: number; x1: number }

/** Bands clipped to the visible width, in pixels; bands wholly off screen are left out. */
export function placeBands(eras: CalendarEra[], months: CalendarMonth[], v: AxisView, width: number): PlacedBand[] {
  const dpy = daysPerYear(months);
  const out: PlacedBand[] = [];
  for (const b of eraBands(eras)) {
    const x0 = b.fromYear === null ? -Infinity : toX(v, b.fromYear * dpy);
    const x1 = b.toYear === null ? Infinity : toX(v, b.toYear * dpy);
    if (x1 <= 0 || x0 >= width) continue;
    out.push({ id: b.id, name: b.name, x0: Math.max(x0, 0), x1: Math.min(x1, width) });
  }
  return out;
}

// ---- ticks ----

export interface Tick { day: number; x: number; label: string; major: boolean; kind: 'year' | 'month' }

/** Smallest of 1, 2, 5 times a power of ten that is at least `n` (and at least 1). */
export function niceStep(n: number): number {
  if (!(n > 1)) return 1;
  const p = 10 ** Math.floor(Math.log10(n));
  for (const m of [1, 2, 5, 10]) if (m * p >= n) return m * p;
  return 10 * p;
}

/** Pixels of one month at which month ticks replace year ticks. */
export const MONTH_TICK_PX = 56;
const YEAR_TICK_PX = 72;
const MAX_TICKS = 400;

/** What the ticks are at this zoom, for the screen reader and the readout: "months" or "every 10 years". */
export function scaleLabel(v: AxisView, months: CalendarMonth[]): string {
  const dpy = daysPerYear(months);
  const ppy = v.ppd * dpy;
  if (ppy / months.length >= MONTH_TICK_PX) return 'months';
  const step = niceStep(YEAR_TICK_PX / ppy);
  return step === 1 ? 'every year' : `every ${step} years`;
}

/**
 * Tick marks for the visible range only. At high zoom: one tick per month (the first month's tick carries the year).
 * At lower zoom: years, every 1, 2, 5, 10... so labels are at least ~70px apart. Never more than a few hundred.
 */
export function axisTicks(v: AxisView, width: number, months: CalendarMonth[], eras: CalendarEra[]): Tick[] {
  const dpy = daysPerYear(months);
  const ppy = v.ppd * dpy;
  const firstYear = Math.floor(toDay(v, 0) / dpy), lastYear = Math.floor(toDay(v, width) / dpy);
  const out: Tick[] = [];
  if (ppy / months.length >= MONTH_TICK_PX) {
    for (let y = firstYear; y <= lastYear && out.length < MAX_TICKS; y++) {
      let before = 0;
      months.forEach((m, i) => {
        const day = y * dpy + before;
        before += m.days;
        const x = toX(v, day);
        if (x < -MONTH_TICK_PX || x > width + MONTH_TICK_PX) return;
        out.push({ day, x, kind: 'month', major: i === 0, label: i === 0 ? `${m.name} ${yearLabel(eras, y)}` : m.name });
      });
    }
    return out;
  }
  const step = niceStep(YEAR_TICK_PX / ppy);
  const major = step * 10;
  for (let y = Math.ceil(firstYear / step) * step; y <= lastYear + 1 && out.length < MAX_TICKS; y += step) {
    const x = toX(v, y * dpy);
    if (x < -YEAR_TICK_PX || x > width + YEAR_TICK_PX) continue;
    out.push({ day: y * dpy, x, kind: 'year', major: y % major === 0, label: yearLabel(eras, y) });
  }
  return out;
}

// ---- lanes ----

export type LaneMode = 'all' | 'era' | 'participant' | 'entry';
export const LANE_MODES: { value: LaneMode; label: string }[] = [
  { value: 'all', label: 'One lane' },
  { value: 'era', label: 'By era' },
  { value: 'participant', label: 'By participant' },
  { value: 'entry', label: 'By event entry' }
];

export interface Lane { key: string; label: string; events: TimelineEvent[] }

/**
 * Groups events (already in time order) into lanes. Lanes appear in the order of their first event, with the
 * "nothing" lanes (no era, no participants, no linked entry) last. In participant mode an event shows in the lane of
 * each of its participants (and in "No participants" when it has none), so one event can appear in several lanes.
 */
export function laneEvents(events: TimelineEvent[], mode: LaneMode, eras: CalendarEra[]): Lane[] {
  const lanes = new Map<string, Lane>();
  const add = (key: string, label: string, e: TimelineEvent) => {
    const l = lanes.get(key) ?? { key, label, events: [] };
    l.events.push(e);
    lanes.set(key, l);
  };
  for (const e of events) {
    if (mode === 'era') {
      const era = e.start.era ? eras.find((x) => x.id === e.start.era) : null;
      add(`era:${e.start.era ?? ''}`, era?.name ?? (e.start.era ? 'Unknown era' : 'No era'), e);
    } else if (mode === 'participant') {
      if (e.participants.length === 0) add('p:', 'No participants', e);
      for (const p of e.participants) add(`p:${p.id}`, p.name, e);
    } else if (mode === 'entry') {
      add(`e:${e.entry?.id ?? ''}`, e.entry?.name ?? 'No linked entry', e);
    } else add('all', 'All events', e);
  }
  const all = [...lanes.values()];
  const empty = (l: Lane) => l.key === 'p:' || l.key === 'e:' || l.key === 'era:';
  return [...all.filter((l) => !empty(l)), ...all.filter(empty)];
}

// ---- packing ----

export const BAR_MIN_PX = 10;
export const ROW_HEIGHT = 30;

/** Rough label width in pixels (no measuring: pure and stable). */
export const labelWidth = (title: string) => Math.min(title.length * 7 + 18, 240);

export interface Placed {
  event: TimelineEvent;
  x: number;
  /** Width of the drawn shape. */
  w: number;
  row: number;
  /** A stretch of days (drawn as a bar) rather than a single day (a marker). */
  range: boolean;
  /** The first place this event appears across lanes (the one that takes the tab stop). */
  primary: boolean;
}
export interface LaidLane { key: string; label: string; rows: number; items: Placed[] }

/**
 * First-fit row packing. An item occupies its shape plus its label (the label sits to the right of a marker or narrow
 * bar, or inside a wide bar), so two items share a row only when neither's label runs into the next shape. `items`
 * must be in time order. Returns the row of each item and the number of rows.
 */
export function packRows(items: { x: number; w: number; label: number }[], gap = 10): { rows: number[]; count: number } {
  const ends: number[] = [];
  const rows = items.map((it) => {
    let r = ends.findIndex((end) => end + gap <= it.x);
    if (r < 0) r = ends.length;
    ends[r] = it.x + Math.max(it.w, it.label);
    return r;
  });
  return { rows, count: ends.length };
}

/** Lays every lane out for the current view. Rows depend on the zoom but not on panning. */
export function layoutLanes(lanes: Lane[], v: AxisView): LaidLane[] {
  const seen = new Set<string>();
  return lanes.map((lane) => {
    const raw = lane.events.map((e) => {
      const x = toX(v, e.from_day);
      const wide = toX(v, e.to_day) - x;
      return { e, x, w: Math.max(wide, BAR_MIN_PX), range: wide >= BAR_MIN_PX, label: labelWidth(e.title) };
    });
    const { rows, count } = packRows(raw);
    const items: Placed[] = raw.map((r, i) => {
      const primary = !seen.has(r.e.id);
      seen.add(r.e.id);
      return { event: r.e, x: r.x, w: r.w, row: rows[i], range: r.range, primary };
    });
    return { key: lane.key, label: lane.label, rows: Math.max(count, 1), items };
  });
}

/** The extent of the events, `[min from_day, max to_day)`, or null with none. */
export function eventExtent(events: TimelineEvent[]): [number, number] | null {
  if (!events.length) return null;
  let a = Infinity, b = -Infinity;
  for (const e of events) { a = Math.min(a, e.from_day); b = Math.max(b, e.to_day); }
  return [a, b];
}

// ---- keyboard ----

export type StepKey = 'next' | 'prev' | 'first' | 'last';

/** The id to move to from `current` in time order (`ids`), or null with no events. No current: next picks the first, prev the last. */
export function stepId(ids: string[], current: string | null, step: StepKey): string | null {
  if (!ids.length) return null;
  const i = current ? ids.indexOf(current) : -1;
  if (step === 'first') return ids[0];
  if (step === 'last') return ids[ids.length - 1];
  if (i < 0) return step === 'next' ? ids[0] : ids[ids.length - 1];
  return ids[clamp(i + (step === 'next' ? 1 : -1), 0, ids.length - 1)];
}

/** Maps a key to a step (Left/Right in time order, Home and End), or null. */
export function stepForKey(key: string): StepKey | null {
  return key === 'ArrowRight' ? 'next' : key === 'ArrowLeft' ? 'prev' : key === 'Home' ? 'first' : key === 'End' ? 'last' : null;
}
