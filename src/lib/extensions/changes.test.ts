import { describe, expect, it, vi } from 'vitest';
import adapterSource from '../data/adapter.ts?raw';
import { ALL_KINDS, ChangeFeed, READS, WRITES, changeOf, watchAdapter } from './changes';

// The adapter is an interface (types only), so its method names are read from the source.
const src = adapterSource;
const methods = [...src.matchAll(/^ {2}([A-Za-z0-9]+)\(/gm)].map((m) => m[1]);

describe('the adapter method classification', () => {
  it('finds the adapter methods (a sanity check on the test itself)', () => {
    expect(methods.length).toBeGreaterThan(200);
    expect(methods).toContain('getChapter');
  });

  it('puts every adapter method in exactly one of READS and WRITES, so a new method forces a decision', () => {
    const unclassified = methods.filter((m) => !READS.has(m) && !Object.hasOwn(WRITES, m));
    expect(unclassified, 'add these to READS or WRITES in changes.ts').toEqual([]);
    const both = methods.filter((m) => READS.has(m) && Object.hasOwn(WRITES, m));
    expect(both).toEqual([]);
  });

  it('lists nothing that is not an adapter method (a typo would hide a real one)', () => {
    const known = new Set(methods);
    expect([...READS, ...Object.keys(WRITES)].filter((m) => !known.has(m))).toEqual([]);
  });

  it('treats the book-content writes as what they are', () => {
    expect(changeOf('saveChapterContent')).toEqual(['chapter']);
    expect(changeOf('updateEntry')).toEqual(['entry']);
    expect(changeOf('deleteBook')).toEqual(ALL_KINDS);
    expect(changeOf('commitImport')).toEqual(ALL_KINDS);
    expect(changeOf('getChapter')).toEqual([]);
    expect(changeOf('createMap')).toEqual([]);
    expect(changeOf('someFutureMethod')).toEqual(ALL_KINDS); // unlisted: assume the worst
    expect(changeOf('constructor')).toEqual(ALL_KINDS);
  });
});

describe('watchAdapter', () => {
  const make = () => ({
    getChapter: vi.fn(async (id: string) => ({ id })),
    saveChapterContent: vi.fn(async () => 'saved'),
    failingWrite: vi.fn(async () => { throw new Error('nope'); }),
    plainValue: 7,
  });

  it('forwards calls and results and reports a successful write once', async () => {
    const a = make();
    const seen: string[] = [];
    const w = watchAdapter(a, (kinds, m) => seen.push(`${m}:${kinds.join(',')}`));
    expect(await w.getChapter('c1')).toEqual({ id: 'c1' });
    expect(await w.saveChapterContent()).toBe('saved');
    expect(w.plainValue).toBe(7);
    expect(seen).toEqual(['saveChapterContent:chapter']);
    expect(a.getChapter).toHaveBeenCalledWith('c1');
  });

  it('does not report a write that failed, and passes the error on', async () => {
    const seen: string[] = [];
    const w = watchAdapter(make(), (_k, m) => seen.push(m));
    await expect(w.failingWrite()).rejects.toThrow('nope');
    expect(seen).toEqual([]);
  });
});

describe('ChangeFeed', () => {
  it('coalesces a burst into one event per window and reports each kind once', () => {
    vi.useFakeTimers();
    const out: unknown[] = [];
    const f = new ChangeFeed(1000, (e) => out.push(e));
    f.note(['chapter']);
    f.note(['chapter', 'entry']);
    vi.advanceTimersByTime(999);
    expect(out).toEqual([]);
    vi.advanceTimersByTime(2);
    expect(out).toEqual([{ kinds: ['chapter', 'entry'] }]);
    vi.advanceTimersByTime(5000);
    expect(out.length).toBe(1);
    vi.useRealTimers();
  });

  it('resync goes out at once and drops what was waiting', () => {
    vi.useFakeTimers();
    const out: unknown[] = [];
    const f = new ChangeFeed(1000, (e) => out.push(e));
    f.note(['entry']);
    f.resync();
    vi.advanceTimersByTime(5000);
    expect(out).toEqual([{ resync: true }]);
    f.note(['glossary']);
    f.dispose();
    vi.advanceTimersByTime(5000);
    expect(out.length).toBe(1);
    vi.useRealTimers();
  });
});
