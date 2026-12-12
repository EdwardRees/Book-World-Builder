/** Scene-break image ornament size: a whole percent of the text width. */
export const ORNAMENT_MIN = 10;
export const ORNAMENT_MAX = 100;

/** A usable size (a whole number from 10 to 100), else null. */
export function cleanSize(v: unknown): number | null {
  return typeof v === 'number' && Number.isInteger(v) && v >= ORNAMENT_MIN && v <= ORNAMENT_MAX ? v : null;
}

/** The break's own size if usable, else the book default if usable, else null. */
export function effectiveSize(own: unknown, bookDefault: unknown): number | null {
  return cleanSize(own) ?? cleanSize(bookDefault);
}

/**
 * Width and height for an ornament: `size` percent of the text width, picture proportions kept (aspect = width/height),
 * height capped at a third of the text height.
 */
export function ornamentBox(size: number, aspect: number, textW: number, textH: number): { w: number; h: number } {
  const a = Number.isFinite(aspect) && aspect > 0 ? aspect : 1;
  let w = (textW * size) / 100;
  let h = w / a;
  if (h > textH / 3) {
    h = textH / 3;
    w = h * a;
  }
  return { w, h };
}
