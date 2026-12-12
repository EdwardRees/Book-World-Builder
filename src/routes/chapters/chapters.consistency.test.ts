// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';

// The REAL manuscript store, with only the data layer and navigation mocked. This proves the dashboard's
// edits reach the state the Write page reads, rather than a mock's idea of it.
const db = vi.hoisted(() => ({ chapters: [] as Record<string, unknown>[] }));
const api = vi.hoisted(() => ({
  listChapterOverview: vi.fn(), listEntries: vi.fn(), listChapters: vi.fn(), getChapter: vi.fn(),
  updateChapterBreakdown: vi.fn(), updateChapterMeta: vi.fn(), saveChapterContent: vi.fn(),
  listBooks: vi.fn(), getBook: vi.fn(), setActiveBook: vi.fn()
}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$app/navigation', () => ({ goto: vi.fn(async () => {}) }));
vi.mock('$lib/stores/settings.svelte', () => ({
  settings: { chaptersLayout: 'cards', chaptersStatus: 'all', chaptersPov: 'all', setChaptersLayout: vi.fn(), setChaptersStatus: vi.fn(), setChaptersPov: vi.fn() }
}));
import Page from './+page.svelte';
import { manuscript } from '$lib/stores/manuscript.svelte';
import { clearLeftBehind } from '$lib/chapterLeftovers';

const full = (id: string, n: number) => ({
  id, book_id: 'b1', position: n, kind: 'chapter', number_label: String(n), title: `T${n}`, word_count: 10, status: 'draft',
  summary_text: null, pov_entry_id: null, location_entry_id: null, timeline_note: null, notes: '{}', content: '{}', updated_at: 't'
});
const settle = async () => { for (let i = 0; i < 12; i++) { await tick(); await Promise.resolve(); } flushSync(); };
let app: ReturnType<typeof mount> | undefined;

beforeEach(() => {
  clearLeftBehind();
  db.chapters = [full('c1', 1), full('c2', 2)];
  const row = (c: Record<string, unknown>) => ({ id: c.id, position: c.position, kind: c.kind, number_label: c.number_label, title: c.title, word_count: c.word_count, status: c.status, summary_text: c.summary_text, pov_entry_id: c.pov_entry_id });
  const sum = (c: Record<string, unknown>) => ({ id: c.id, position: c.position, kind: c.kind, number_label: c.number_label, title: c.title, word_count: c.word_count, status: c.status });
  api.listChapterOverview.mockReset().mockImplementation(async () => db.chapters.map(row));
  api.listEntries.mockReset().mockResolvedValue([]);
  api.listChapters.mockReset().mockImplementation(async () => db.chapters.map(sum));
  api.getChapter.mockReset().mockImplementation(async (id: string) => ({ ...db.chapters.find((c) => c.id === id)! }));
  api.updateChapterBreakdown.mockReset().mockImplementation(async (id: string, p: { summary?: string }) => {
    const c = db.chapters.find((x) => x.id === id)!;
    if (p.summary !== undefined) c.summary_text = p.summary;
  });
  api.updateChapterMeta.mockReset().mockImplementation(async (id: string, m: { status: string }) => {
    const c = db.chapters.find((x) => x.id === id)!;
    c.status = m.status;
    return sum(c);
  });
  api.saveChapterContent.mockReset().mockResolvedValue({ word_count: 0, updated_at: 't', revision_created: false });
  api.listBooks.mockReset().mockResolvedValue([]);
  manuscript.book = { world_id: 'w', book_id: 'b1', title: 'B', subtitle: null, author: null, trim_size: '5x8' } as never;
  manuscript.chapters = db.chapters.map(sum) as never;
  manuscript.current = { ...db.chapters[0] } as never;
  manuscript.error = null;
});
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

describe('Chapters page and the real manuscript store', () => {
  it('editing a summary here is what the Write page breakdown shows', async () => {
    app = mount(Page, { target: document.body });
    await settle();
    const card = document.querySelectorAll<HTMLElement>('[data-testid="chapter-card"]')[0];
    const ta = card.querySelector<HTMLTextAreaElement>('textarea')!;
    ta.value = 'Mara finds the letter.';
    ta.dispatchEvent(new Event('input', { bubbles: true }));
    ta.dispatchEvent(new Event('blur'));
    await settle();

    expect(api.updateChapterBreakdown).toHaveBeenCalledWith('c1', { summary: 'Mara finds the letter.' });
    expect(manuscript.current?.summary_text).toBe('Mara finds the letter.');

    const status = card.querySelector<HTMLSelectElement>('select[aria-label^="Status of"]')!;
    status.value = 'final';
    status.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(manuscript.chapters.find((c) => c.id === 'c1')?.status).toBe('final');
    expect(manuscript.current?.status).toBe('final');

    // open another chapter and come back: the saved text is what loads
    await manuscript.open('c2');
    expect(manuscript.current?.id).toBe('c2');
    card.querySelector<HTMLButtonElement>('button.title')!.click();
    await settle();
    expect(manuscript.current?.id).toBe('c1');
    expect(manuscript.current?.summary_text).toBe('Mara finds the letter.');
  });
  it('a rejected save belongs to its own card: another chapter\'s failed flush does not alert this one, and a later save clears it', async () => {
    app = mount(Page, { target: document.body });
    await settle();
    const cardAt = (i: number) => document.querySelectorAll<HTMLElement>('[data-testid="chapter-card"]')[i];
    const typeAndBlur = (i: number, v: string) => {
      const ta = cardAt(i).querySelector<HTMLTextAreaElement>('textarea')!;
      ta.value = v;
      ta.dispatchEvent(new Event('input', { bubbles: true }));
      ta.dispatchEvent(new Event('blur'));
    };
    // 1. A queued patch for B (from the Write page) is rejected when A's save flushes it first; A itself saves fine.
    const ok = api.updateChapterBreakdown.getMockImplementation()!;
    api.updateChapterBreakdown.mockImplementation(async (id: string, p: { summary?: string }) => { if (id === 'c2') throw new Error('B failed'); return ok(id, p); });
    manuscript.queueBreakdown('c2', { notes: '{"a":1}' });
    typeAndBlur(0, 'A saved');
    await settle();
    expect(cardAt(0).querySelector('[role="alert"]')).toBeNull();
    // 2. A's own save is rejected: only A's card alerts.
    api.updateChapterBreakdown.mockImplementation(async (id: string) => { if (id === 'c1') throw new Error('A failed'); });
    typeAndBlur(0, 'A rejected');
    await settle();
    expect(cardAt(0).querySelector('[role="alert"]')).toBeTruthy();
    expect(cardAt(1).querySelector('[role="alert"]')).toBeNull();
    // 3. A saves successfully on a retry (blur, no new typing): its alert clears.
    api.updateChapterBreakdown.mockImplementation(ok);
    cardAt(0).querySelector('textarea')!.dispatchEvent(new Event('blur'));
    await settle();
    expect(cardAt(0).querySelector('[role="alert"]')).toBeNull();
  });
});
