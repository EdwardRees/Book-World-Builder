import { describe, expect, it } from 'vitest';
import { acquirePageLock, type LockManagerLike } from './lock';
import { probeOpfs, requestPersistence } from './opfs';
import { backupDue, backupFileName, daysSince, lastBackupText } from './backup';
import { isIosSafari } from './install';

/** A tiny model of navigator.locks: one holder per name, `ifAvailable` answers null when taken. */
function fakeLocks(initiallyHeld = false) {
  let taken = initiallyHeld;
  const locks: LockManagerLike & { release(): void } = {
    async request(_name, _opts, cb) {
      if (taken) return cb(null);
      taken = true;
      return cb({});
    },
    release() { taken = false; }
  };
  return locks;
}

describe('the single-tab lock', () => {
  it('is busy when another page holds it (after the retries)', async () => {
    expect(await acquirePageLock(fakeLocks(true), { retries: 2, delayMs: 1 })).toBe('busy');
  });

  it('is granted when free, and a retry succeeds once the other page lets go', async () => {
    const locks = fakeLocks(true);
    setTimeout(() => locks.release(), 20);
    expect(await acquirePageLock(locks, { retries: 20, delayMs: 5 })).toBe('held');
  });

  it('answers unsupported without the Web Locks API, and asking twice does not deadlock', async () => {
    expect(await acquirePageLock(null, { retries: 0 })).toBe('unsupported');
    const locks = fakeLocks();
    expect(await acquirePageLock(locks, { retries: 0 })).toBe('held');
    expect(await acquirePageLock(locks, { retries: 0 })).toBe('held');
  });
});

describe('OPFS probe and persistence request', () => {
  it('fails with a plain reason when the API is missing, too old, or throws', async () => {
    expect(await probeOpfs(undefined)).toMatchObject({ ok: false });
    expect(await probeOpfs({})).toMatchObject({ ok: false });
    const r = await probeOpfs({ getDirectory: async () => { throw new Error('SecurityError'); } });
    expect(r).toMatchObject({ ok: false });
    expect((r as { reason: string }).reason).toContain('SecurityError');
  });

  it('passes when the root directory can be opened', async () => {
    expect(await probeOpfs({ getDirectory: async () => ({}) })).toEqual({ ok: true });
  });

  it('records granted, denied, and unsupported', async () => {
    expect(await requestPersistence({ persist: async () => true })).toBe('granted');
    expect(await requestPersistence({ persist: async () => false })).toBe('denied');
    expect(await requestPersistence({ persisted: async () => true, persist: async () => false })).toBe('granted');
    expect(await requestPersistence({ persist: async () => { throw new Error('x'); } })).toBe('denied');
    expect(await requestPersistence({})).toBe('unsupported');
    expect(await requestPersistence(undefined)).toBe('unsupported');
  });
});

describe('backup helpers', () => {
  it('names the file by local date', () => {
    expect(backupFileName(new Date(2026, 10, 9))).toBe('worldforge-backup-2026-11-09.db');
  });

  it('counts whole days and tolerates junk', () => {
    const now = new Date('2026-11-29T12:00:00Z');
    expect(daysSince('2026-11-22T12:00:00Z', now)).toBe(7);
    expect(daysSince('nonsense', now)).toBeNull();
    expect(daysSince(null, now)).toBeNull();
  });

  it('reminds after a week, only when there is data', () => {
    const now = new Date('2026-11-29T12:00:00Z');
    expect(backupDue('2026-11-20T00:00:00Z', null, true, now)).toBe(true);
    expect(backupDue('2026-11-27T00:00:00Z', null, true, now)).toBe(false);
    expect(backupDue('2026-11-01T00:00:00Z', null, false, now)).toBe(false);
    expect(backupDue(null, '2026-11-01T00:00:00Z', true, now)).toBe(true); // never backed up: counts from first use
    expect(backupDue(null, null, true, now)).toBe(false);
  });

  it('describes the last backup in words', () => {
    const now = new Date('2026-11-29T12:00:00Z');
    expect(lastBackupText(null, now)).toBe('Never backed up');
    expect(lastBackupText('2026-11-29T01:00:00Z', now)).toBe('Backed up today');
    expect(lastBackupText('2026-11-28T01:00:00Z', now)).toBe('Backed up yesterday');
    expect(lastBackupText('2026-11-24T01:00:00Z', now)).toBe('Backed up 5 days ago');
  });
});

describe('install help', () => {
  it('recognises iOS Safari but not iOS Chrome or desktop', () => {
    const safari = 'Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1';
    expect(isIosSafari(safari)).toBe(true);
    expect(isIosSafari(safari.replace('Safari/604.1', 'CriOS/120 Safari/604.1'))).toBe(false);
    expect(isIosSafari('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Version/17.0 Safari/605.1.15', 5)).toBe(true); // iPadOS
    expect(isIosSafari('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Version/17.0 Safari/605.1.15', 0)).toBe(false);
  });
});
