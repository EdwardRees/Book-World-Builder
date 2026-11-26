// Pure helpers for the atlas (IDEA.md 4.8). Data coordinates are normalized 0..1 on both axes. The canvas
// works in "map space": x runs 0..aspect (image width/height), y runs 0..1, so the picture is never
// distorted. The view is a zoom factor (>= 1) plus a centre in map space.
import type { MapPoint, MapSummary, PathKind, PinIcon } from './types';

export const MIN_ZOOM = 1;
export const MAX_ZOOM = 16;
export const SMALL_STEP = 0.005;
export const LARGE_STEP = 0.05;
export const DEFAULT_ASPECT = 4 / 3;

export type ItemKind = 'pin' | 'region' | 'path';
export type Tool = 'select' | 'pin' | 'region' | 'path';

export interface View { zoom: number; cx: number; cy: number }
export interface Box { x: number; y: number; w: number; h: number }

export const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
export const clamp01 = (v: number) => clamp(v, 0, 1);

/** Aspect ratio from image metadata; a sensible default when unknown. */
export function aspectOf(width: number | null | undefined, height: number | null | undefined): number {
  return width && height && width > 0 && height > 0 ? width / height : DEFAULT_ASPECT;
}

export const toMapSpace = (p: MapPoint, aspect: number): MapPoint => [p[0] * aspect, p[1]];
export const fromMapSpace = (p: MapPoint, aspect: number): MapPoint => [p[0] / aspect, p[1]];

export const initialView = (aspect: number): View => ({ zoom: 1, cx: aspect / 2, cy: 0.5 });

/** Keeps the zoom in range and the visible window inside the map. */
export function clampView(v: View, aspect: number): View {
  const zoom = clamp(v.zoom, MIN_ZOOM, MAX_ZOOM);
  const hw = aspect / zoom / 2, hh = 1 / zoom / 2;
  return { zoom, cx: clamp(v.cx, hw, aspect - hw), cy: clamp(v.cy, hh, 1 - hh) };
}

/** The visible window in map space (the SVG viewBox). */
export function viewBox(v: View, aspect: number): Box {
  const c = clampView(v, aspect);
  const w = aspect / c.zoom, h = 1 / c.zoom;
  return { x: c.cx - w / 2, y: c.cy - h / 2, w, h };
}

/** Zooms by `factor`, keeping the map-space point `anchor` (default: the centre) fixed on screen. */
export function zoomAt(v: View, aspect: number, factor: number, anchor?: MapPoint): View {
  const zoom = clamp(v.zoom * factor, MIN_ZOOM, MAX_ZOOM);
  const a = anchor ?? [v.cx, v.cy];
  const k = v.zoom / zoom;
  return clampView({ zoom, cx: a[0] + (v.cx - a[0]) * k, cy: a[1] + (v.cy - a[1]) * k }, aspect);
}

/** Pans by a fraction of the visible window (positive x moves right, positive y moves down). */
export function panBy(v: View, aspect: number, fx: number, fy: number): View {
  return clampView({ ...v, cx: v.cx + (fx * aspect) / v.zoom, cy: v.cy + fy / v.zoom }, aspect);
}

export const centerOn = (v: View, aspect: number, p: MapPoint): View => {
  const m = toMapSpace(p, aspect);
  return clampView({ ...v, cx: m[0], cy: m[1] }, aspect);
};

/** The normalized point at the centre of the view. */
export const viewCenter = (v: View, aspect: number): MapPoint => {
  const c = clampView(v, aspect);
  return [clamp01(c.cx / aspect), clamp01(c.cy)];
};

/**
 * Screen position -> normalized map coordinates (clamped to 0..1), for an SVG of `rect` size showing `box`
 * with preserveAspectRatio "meet" (the picture is centred and may be letter-boxed).
 */
export function screenToNormalized(
  rect: { left: number; top: number; width: number; height: number }, box: Box, aspect: number,
  clientX: number, clientY: number
): MapPoint {
  if (rect.width <= 0 || rect.height <= 0) return [0.5, 0.5];
  const scale = Math.max(box.w / rect.width, box.h / rect.height); // map units per screen px
  const offX = (rect.width - box.w / scale) / 2;
  const offY = (rect.height - box.h / scale) / 2;
  const mx = box.x + (clientX - rect.left - offX) * scale;
  const my = box.y + (clientY - rect.top - offY) * scale;
  return [clamp01(mx / aspect), clamp01(my)];
}

/** Map-space point -> screen offset from the SVG's top-left (inverse of the above, unclamped). */
export function normalizedToScreen(
  rect: { width: number; height: number }, box: Box, aspect: number, p: MapPoint
): { x: number; y: number } {
  const scale = Math.max(box.w / rect.width, box.h / rect.height);
  const offX = (rect.width - box.w / scale) / 2;
  const offY = (rect.height - box.h / scale) / 2;
  return { x: offX + (p[0] * aspect - box.x) / scale, y: offY + (p[1] - box.y) / scale };
}

/** Map units per screen pixel; used to keep pins and labels a constant on-screen size. */
export function unitsPerPixel(rect: { width: number; height: number }, box: Box): number {
  if (rect.width <= 0 || rect.height <= 0) return box.w / 800;
  return Math.max(box.w / rect.width, box.h / rect.height);
}

// ---- keyboard movement ----

/** Normalized movement for an arrow key: small by default, large with Shift; finer when zoomed in. */
export function arrowDelta(key: string, shift: boolean, zoom = 1): MapPoint | null {
  const s = (shift ? LARGE_STEP : SMALL_STEP) / Math.max(1, zoom);
  switch (key) {
    case 'ArrowLeft': return [-s, 0];
    case 'ArrowRight': return [s, 0];
    case 'ArrowUp': return [0, -s];
    case 'ArrowDown': return [0, s];
    default: return null;
  }
}

/** Limits a move so no point leaves 0..1; the whole shape keeps its form. */
export function clampDelta(points: MapPoint[], dx: number, dy: number): MapPoint {
  if (points.length === 0) return [0, 0];
  const xs = points.map((p) => p[0]), ys = points.map((p) => p[1]);
  return [
    clamp(dx, -Math.min(...xs), 1 - Math.max(...xs)),
    clamp(dy, -Math.min(...ys), 1 - Math.max(...ys))
  ];
}

const round = (n: number) => Math.round(n * 1e6) / 1e6;

export function translatePoints(points: MapPoint[], dx: number, dy: number): MapPoint[] {
  const [mx, my] = clampDelta(points, dx, dy);
  return points.map((p) => [round(clamp01(p[0] + mx)), round(clamp01(p[1] + my))]);
}

// ---- geometry ----

export function polygonCentroid(points: MapPoint[]): MapPoint {
  if (points.length === 0) return [0.5, 0.5];
  let a = 0, cx = 0, cy = 0;
  for (let i = 0; i < points.length; i++) {
    const [x0, y0] = points[i], [x1, y1] = points[(i + 1) % points.length];
    const f = x0 * y1 - x1 * y0;
    a += f; cx += (x0 + x1) * f; cy += (y0 + y1) * f;
  }
  if (Math.abs(a) < 1e-12) {
    return [points.reduce((s, p) => s + p[0], 0) / points.length, points.reduce((s, p) => s + p[1], 0) / points.length];
  }
  return [cx / (3 * a), cy / (3 * a)];
}

/** The point halfway along the polyline's length (where a path's label goes). */
export function pathMidpoint(points: MapPoint[]): MapPoint {
  if (points.length === 0) return [0.5, 0.5];
  if (points.length === 1) return points[0];
  const lens: number[] = [];
  let total = 0;
  for (let i = 1; i < points.length; i++) {
    const l = Math.hypot(points[i][0] - points[i - 1][0], points[i][1] - points[i - 1][1]);
    lens.push(l); total += l;
  }
  if (total === 0) return points[0];
  let left = total / 2;
  for (let i = 0; i < lens.length; i++) {
    if (left <= lens[i]) {
      const t = lens[i] === 0 ? 0 : left / lens[i];
      return [points[i][0] + (points[i + 1][0] - points[i][0]) * t, points[i][1] + (points[i + 1][1] - points[i][1]) * t];
    }
    left -= lens[i];
  }
  return points[points.length - 1];
}

/** SVG `points` attribute for map-space polygons/polylines. */
export const svgPoints = (points: MapPoint[], aspect: number) =>
  points.map((p) => `${round(p[0] * aspect)},${round(p[1])}`).join(' ');

// ---- points-table editing (each returns a new array) ----

export function insertPointAfter(points: MapPoint[], index: number): MapPoint[] {
  const i = clamp(index, 0, points.length - 1);
  const a = points[i], b = points[i + 1];
  const p: MapPoint = b
    ? [round((a[0] + b[0]) / 2), round((a[1] + b[1]) / 2)]
    : [round(clamp01(a[0] + LARGE_STEP)), round(clamp01(a[1] + LARGE_STEP))];
  return [...points.slice(0, i + 1), p, ...points.slice(i + 1)];
}

export function removePoint(points: MapPoint[], index: number, min: number): MapPoint[] {
  return points.length <= min || index < 0 || index >= points.length ? points : points.filter((_, i) => i !== index);
}

export function movePoint(points: MapPoint[], index: number, dir: -1 | 1): MapPoint[] {
  const j = index + dir;
  if (index < 0 || index >= points.length || j < 0 || j >= points.length) return points;
  const out = [...points];
  [out[index], out[j]] = [out[j], out[index]];
  return out;
}

export function setPoint(points: MapPoint[], index: number, p: MapPoint): MapPoint[] {
  return points.map((q, i) => (i === index ? p : q));
}

/** Default shapes for "add at the centre of the view" (no pointer needed). */
export function defaultRegion(c: MapPoint, size = 0.1): MapPoint[] {
  const pts: MapPoint[] = [[c[0], c[1] - size], [c[0] + size, c[1] + size], [c[0] - size, c[1] + size]];
  return fitInside(pts);
}
export function defaultPath(c: MapPoint, size = 0.1): MapPoint[] {
  return fitInside([[c[0] - size, c[1]], [c[0] + size, c[1]]]);
}
function fitInside(points: MapPoint[]): MapPoint[] {
  const shift = (vals: number[]) => (Math.min(...vals) < 0 ? -Math.min(...vals) : Math.max(...vals) > 1 ? 1 - Math.max(...vals) : 0);
  const mx = shift(points.map((p) => p[0])), my = shift(points.map((p) => p[1]));
  return points.map((p) => [round(clamp01(p[0] + mx)), round(clamp01(p[1] + my))]);
}

/** Parses a coordinate typed in a form field; null when it isn't a number in 0..1. */
export function parseCoord(text: string): number | null {
  const t = text.trim();
  if (t === '' || !/^[+-]?(\d+\.?\d*|\.\d+)$/.test(t)) return null;
  const n = Number(t);
  return n >= 0 && n <= 1 ? n : null;
}

// ---- styles ----

export const COLOR_NAMES = ['red', 'orange', 'yellow', 'green', 'teal', 'blue', 'purple', 'pink', 'brown', 'gray', 'black', 'white'] as const;
const HEX = /^#(?:[0-9a-f]{3}|[0-9a-f]{6})$/i;

/** A colour safe to put in an SVG attribute (hex or a known name), or the fallback. Mirrors the backend whitelist. */
export function safeColor(c: string | null | undefined, fallback = 'var(--accent)'): string {
  const t = (c ?? '').trim().toLowerCase();
  return HEX.test(t) || (COLOR_NAMES as readonly string[]).includes(t) ? t : fallback;
}

export const PATH_KINDS: { kind: PathKind; label: string }[] = [
  { kind: 'road', label: 'Road' }, { kind: 'river', label: 'River' }, { kind: 'border', label: 'Border' },
  { kind: 'route', label: 'Route' }, { kind: 'other', label: 'Other' }
];

/** Stroke pattern per kind (screen pixels): kinds differ by dash and width, never colour alone. */
export const PATH_STYLE: Record<PathKind, { width: number; dash: string; cap: 'butt' | 'round' }> = {
  road: { width: 3, dash: '', cap: 'butt' },
  river: { width: 4, dash: '14 4 3 4', cap: 'butt' },
  border: { width: 2, dash: '9 6', cap: 'butt' },
  route: { width: 3, dash: '1 6', cap: 'round' },
  other: { width: 1.5, dash: '', cap: 'butt' }
};

export const PIN_ICONS: PinIcon[] = ['pin', 'city', 'town', 'castle', 'tower', 'ruin', 'cave', 'mountain', 'port', 'camp', 'star', 'flag'];

/** Marker outline centred on (0,0), about 16 units across; shapes differ so icons aren't colour-coded. */
export function iconPath(icon: PinIcon | null | undefined): string {
  switch (icon) {
    case 'city': return 'M-8,-8H8V8H-8Z';
    case 'town': return 'M0,-9L9,0L0,9L-9,0Z';
    case 'castle': return 'M-8,8V-6H-4V-3H-1.5V-6H1.5V-3H4V-6H8V8Z';
    case 'tower': return 'M-4,9V-9H4V9Z';
    case 'ruin': return 'M-9,-7L9,-7L0,8Z';
    case 'cave': return 'M-9,8A9,12 0 0 1 9,8Z';
    case 'mountain': return 'M-10,8L-3,-8L1,-1L4,-5L10,8Z';
    case 'port': return 'M-8,0A8,8 0 1 0 8,0A8,8 0 1 0 -8,0M-1.5,-6H1.5V6H-1.5Z';
    case 'camp': return 'M0,-9L9,8H-9Z';
    case 'star': return 'M0,-10L2.9,-3.4L10,-3L4.5,1.6L6.2,8.5L0,4.8L-6.2,8.5L-4.5,1.6L-10,-3L-2.9,-3.4Z';
    case 'flag': return 'M-6,9V-9H8L3,-4L8,1H-4V9Z';
    default: return 'M-7,0A7,7 0 1 0 7,0A7,7 0 1 0 -7,0Z';
  }
}

// ---- map tree ----

export interface TreeRow { map: MapSummary; depth: number }

/** Maps in tree order (children under their parent, siblings by name). A parent missing from the list, or a cycle, shows as a root. */
export function mapTree(maps: MapSummary[]): TreeRow[] {
  const byId = new Map(maps.map((m) => [m.id, m]));
  const kids = new Map<string | null, MapSummary[]>();
  for (const m of maps) {
    const p = m.parent_map_id && byId.has(m.parent_map_id) && m.parent_map_id !== m.id ? m.parent_map_id : null;
    kids.set(p, [...(kids.get(p) ?? []), m]);
  }
  const byName = (a: MapSummary, b: MapSummary) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' });
  const out: TreeRow[] = [];
  const seen = new Set<string>();
  const walk = (parent: string | null, depth: number) => {
    for (const m of (kids.get(parent) ?? []).sort(byName)) {
      if (seen.has(m.id)) continue;
      seen.add(m.id);
      out.push({ map: m, depth });
      walk(m.id, depth + 1);
    }
  };
  walk(null, 0);
  for (const m of [...maps].sort(byName)) if (!seen.has(m.id)) { seen.add(m.id); out.push({ map: m, depth: 0 }); walk(m.id, 1); }
  return out;
}

/** Ids of a map and all of its sub-maps: none of them may become its parent. */
export function descendantIds(maps: MapSummary[], id: string): Set<string> {
  const out = new Set<string>([id]);
  let grew = true;
  while (grew) {
    grew = false;
    for (const m of maps) if (m.parent_map_id && out.has(m.parent_map_id) && !out.has(m.id)) { out.add(m.id); grew = true; }
  }
  return out;
}

/** The map attached to a place entry, other than `exceptId` (for "Open map" drill-down). */
export function mapForEntry(maps: MapSummary[], entryId: string | null, exceptId: string | null = null): MapSummary | null {
  if (!entryId) return null;
  return maps.find((m) => m.entry_id === entryId && m.id !== exceptId) ?? null;
}
