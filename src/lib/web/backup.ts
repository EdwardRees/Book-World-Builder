/** Pure helpers for the browser backup: file name, reminder timing, and the download itself. */

export const REMIND_AFTER_DAYS = 7;

/** `worldforge-backup-YYYY-MM-DD.db`, by the local date. */
export function backupFileName(now: Date = new Date()): string {
  const p = (n: number) => String(n).padStart(2, '0');
  return `worldforge-backup-${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}.db`;
}

/** Whole days from an ISO timestamp to `now`; null when the timestamp is missing or unreadable. */
export function daysSince(iso: string | null | undefined, now: Date = new Date()): number | null {
  if (!iso) return null;
  const t = Date.parse(iso);
  if (Number.isNaN(t)) return null;
  return Math.max(0, Math.floor((now.getTime() - t) / 86_400_000));
}

/**
 * Should the page gently suggest a backup? Only when there is something to lose and it has been over a week since the
 * last backup (or, if there never was one, since the work began).
 */
export function backupDue(lastBackup: string | null, firstSeen: string | null, hasData: boolean, now: Date = new Date()): boolean {
  if (!hasData) return false;
  const d = daysSince(lastBackup ?? firstSeen, now);
  return d !== null && d >= REMIND_AFTER_DAYS;
}

/** A friendly "last backed up" line. */
export function lastBackupText(lastBackup: string | null, now: Date = new Date()): string {
  const d = daysSince(lastBackup, now);
  if (d === null) return 'Never backed up';
  if (d === 0) return 'Backed up today';
  if (d === 1) return 'Backed up yesterday';
  return `Backed up ${d} days ago`;
}

/** Hands `bytes` to the browser as a file download. */
export function downloadBytes(bytes: Uint8Array, filename: string, doc: Document = document): void {
  const blob = new Blob([bytes.slice().buffer as ArrayBuffer], { type: 'application/vnd.sqlite3' });
  const url = URL.createObjectURL(blob);
  const a = doc.createElement('a');
  a.href = url;
  a.download = filename;
  a.rel = 'noopener';
  doc.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 30_000);
}
