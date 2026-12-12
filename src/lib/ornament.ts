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
