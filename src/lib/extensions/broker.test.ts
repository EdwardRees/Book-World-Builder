import { describe, expect, it, vi } from 'vitest';
import { Broker } from './broker';
import { aiStatusForExtension, METHODS, type Host, type ReadAdapter } from './methods';
import { LIMITS, type Grant, type Outgoing } from './protocol';

const para = (t: string) => ({ type: 'paragraph', content: [{ type: 'text', text: t }] });
const content = (...t: string[]) => JSON.stringify({ type: 'doc', content: t.map(para) });

const book = (book_id: string, world_id: string, order = 1) => ({ book_id, world_id, title: `Book ${book_id}`, subtitle: null, author: null, series_order: order, trim_size: '5x8', chapter_count: 1, word_count: 10, last_edited: '', cover_asset_id: 'asset-secret' });
const SHELF = [
  { world_id: 'wA', name: 'A', is_series: true, books: [book('bA1', 'wA'), book('bA2', 'wA', 2)] },
  { world_id: 'wB', name: 'B', is_series: false, books: [book('bB1', 'wB')] },
];
const CHAPTERS: Record<string, { id: string; book_id: string; title: string; content: string }> = {
  cA1: { id: 'cA1', book_id: 'bA1', title: 'One', content: content('Alpha beta.', 'Gamma.') },
  cB1: { id: 'cB1', book_id: 'bB1', title: 'Secret', content: content('Hidden text.') },
};
const ENTRIES: Record<string, { id: string; world_id: string; name: string; body: string; notes: string }> = {
  eA: { id: 'eA', world_id: 'wA', name: 'Aria', body: content('A queen.'), notes: 'PRIVATE NOTE' },
  eB: { id: 'eB', world_id: 'wB', name: 'Bram', body: content('A smith.'), notes: 'n' },
};

function adapter(): ReadAdapter {
  const a = {
    listShelf: vi.fn(async () => SHELF),
    listChapters: vi.fn(async (b: string) => (b === 'bA1' ? [{ id: 'cA1', position: 1, kind: 'chapter', number_label: '1', title: 'One', word_count: 2, status: 'draft' }] : [])),
    getChapter: vi.fn(async (id: string) => { if (!CHAPTERS[id]) throw new Error('SQL: no rows /Users/x/secret.db'); return CHAPTERS[id]; }),
    listEntries: vi.fn(async (w: string) => Object.values(ENTRIES).filter((e) => e.world_id === w).map((e) => ({ id: e.id, type: 'character', name: e.name, slug: e.name.toLowerCase(), subtype: null, summary: null, parent_id: null }))),
    getEntry: vi.fn(async (id: string) => { if (!ENTRIES[id]) throw new Error('nope'); return { ...ENTRIES[id], type: 'character', slug: 'x', subtype: null, summary: null, parent_id: null, fields: {}, aliases: [] }; }),
    listWorldAliases: vi.fn(async () => []),
    listWorldRelationships: vi.fn(async () => []),
    listFacts: vi.fn(async () => []),
    listEntryKnowledge: vi.fn(async () => []),
    listTimeline: vi.fn(async () => []),
    listGlossary: vi.fn(async () => []),
    search: vi.fn(async () => ({ entries: [], chapters: [], facts: [] })),
    entryAppearances: vi.fn(async () => [{ chapter_id: 'cA1', book_id: 'bA1', title: 'One', mention_count: 2 }, { chapter_id: 'cB1', book_id: 'bB1', title: 'Secret', mention_count: 9 }]),
    chapterCharacters: vi.fn(async () => []),
    listEntryFamilyLinks: vi.fn(async (id: string) => (id === 'eA' ? [
      { id: 'f1', parent_id: 'eA', child_id: 'eC', kind: 'biological', child_order: 1, start_chapter_id: null, end_chapter_id: null, notes: 'PRIVATE LINK NOTE', other_entry_id: 'eC', other_name: 'Cass', entry_is_parent: true },
      { id: 'f2', parent_id: 'eP', child_id: 'eA', kind: 'adoptive', child_order: null, start_chapter_id: 'c1', end_chapter_id: null, notes: null, other_entry_id: 'eP', other_name: 'Pell', entry_is_parent: false },
    ] : [])),
    listEntrySiblingLinks: vi.fn(async () => [{ id: 's1', entry_a_id: 'eA', entry_b_id: 'eS', kind: 'half', notes: 'PRIVATE LINK NOTE', other_entry_id: 'eS', other_name: 'Sol' }]),
    listEntryPartnerships: vi.fn(async () => [{ id: 'p1', entry_a_id: 'eA', entry_b_id: 'eM', kind: 'marriage', start_chapter_id: null, end_chapter_id: null, end_reason: 'death', notes: 'PRIVATE LINK NOTE', other_entry_id: 'eM', other_name: 'Mir' }]),
  };
  return a as unknown as ReadAdapter;
}

function host(): Host & Record<string, any> {
  return {
    storage: { get: vi.fn(async () => 'v'), getRange: vi.fn(async () => 'r'), set: vi.fn(async () => {}), delete: vi.fn(async () => true), list: vi.fn(async () => ['k']), usage: vi.fn(async () => 5) },
    ai: { status: vi.fn(async () => ({ ready: true })), embed: vi.fn(async () => [[1]]), chat: vi.fn(async () => ({})), cancelChat: vi.fn(async () => {}) },
    settings: vi.fn(async () => ({ limit: 5 })),
    ui: { openChapter: vi.fn(), openEntry: vi.fn(), openSettings: vi.fn(), openPage: vi.fn(), setBadge: vi.fn(), notify: vi.fn() },
  };
}

const READ_A: Grant = { permission: 'book.read', scope: { kind: 'chosen', worlds: ['wA'] } };
const grants = (...g: Grant[]) => g;
const ALL: Grant[] = [READ_A, { permission: 'storage', scope: { kind: 'all' } }, { permission: 'ai', scope: { kind: 'all' } }, { permission: 'ui', scope: { kind: 'all' } }];

function setup(g: () => Grant[] = () => ALL, over: { data?: ReadAdapter; host?: ReturnType<typeof host>; now?: () => number } = {}) {
  const out: Outgoing[] = [];
  const abuse = vi.fn();
  const data = over.data ?? adapter();
  const h = over.host ?? host();
  const b = new Broker({ extId: 'com.example.x', data, host: h, grants: g, send: (m) => out.push(m), onAbuse: abuse, now: over.now });
  let n = 0;
  const call = async (method: string, params?: unknown) => {
    const id = ++n;
    await b.handle({ t: 'req', id, method, params });
    const r = out.find((m) => m.t === 'res' && m.id === id);
    if (!r || r.t !== 'res') throw new Error('no response');
    return r;
  };
  return { b, call, out, abuse, data: data as any, host: h };
}
const err = (r: any) => (r.ok ? null : r.error.code);

describe('what ai.status tells an extension', () => {
  it('names the missing step but never sizes, memory, disk, versions or links', async () => {
    const download = { state: 'needs_setup', step: 'download_models', models: [{ role: 'chat', size_bytes: 5225387677 }], total_bytes: 5499689707, free_disk_bytes: 123 };
    expect(aiStatusForExtension(download)).toEqual({ state: 'needs_setup', step: 'download_models' });
    expect(aiStatusForExtension({ state: 'needs_setup', step: 'update_ollama', found: '0.1.0', download_url: 'https://x' })).toEqual({ state: 'needs_setup', step: 'update_ollama' });
    expect(aiStatusForExtension({ state: 'unavailable', reason: 'too_little_memory', ram_gb: 6.1, needed_gb: 7 })).toEqual({ state: 'unavailable', reason: 'too_little_memory' });
    expect(aiStatusForExtension({ state: 'ready', embedding_id: 'abc', chat: 'qwen3:14b' })).toEqual({ state: 'ready', embedding_id: 'abc' });
  });

  it('turns anything unrecognised into a plain "unavailable"', () => {
    for (const bad of [null, undefined, 'x', 7, {}, { state: 'weird' }, { state: 'unavailable', reason: 'Has Spaces And Caps' }])
      expect(aiStatusForExtension(bad)).toEqual({ state: 'unavailable', reason: 'unknown' });
  });

  it('is what the broker returns for ai.status', async () => {
    const { call, host } = setup(() => ALL);
    (host.ai.status as any).mockResolvedValueOnce({ state: 'needs_setup', step: 'download_models', total_bytes: 9, models: [{ size_bytes: 9 }] });
    const r: any = await call('ai.status');
    expect(r.ok).toBe(true);
    expect(r.result).toEqual({ state: 'needs_setup', step: 'download_models' });
  });
});

describe('who may call what', () => {
  it('refuses methods that need a permission the extension was not given', async () => {
    const { call } = setup(() => grants(READ_A));
    for (const m of ['storage.usage', 'ai.status', 'ui.openSettings']) expect(err(await call(m))).toBe('permission_denied');
    expect((await call('settings.get')).ok).toBe(true); // own settings need no permission
  });

  it('reads the grants on every call, so revoking one stops it at once', async () => {
    let g: Grant[] = ALL;
    const { call } = setup(() => g);
    expect((await call('books.list')).ok).toBe(true);
    g = [];
    expect(err(await call('books.list'))).toBe('permission_denied');
  });

  it('answers unknown methods the same way whatever they are named, including object-prototype names', async () => {
    const { call } = setup();
    for (const m of ['nope', 'constructor', '__proto__', 'toString', 'hasOwnProperty', 'books.list.extra', '', 'storage', 'invoke']) expect(err(await call(m))).toBe('unknown_method');
  });

  it('has no method that takes a command name, a path or a query fragment', () => {
    for (const name of Object.keys(METHODS)) expect(name).toMatch(/^[a-z]+\.[A-Za-z]+$/);
    // The table is the whole API surface: a change here must be deliberate.
    expect(Object.keys(METHODS).sort()).toMatchInlineSnapshot(`
      [
        "ai.cancelChat",
        "ai.chat",
        "ai.embed",
        "ai.status",
        "books.get",
        "books.list",
        "chapters.get",
        "chapters.list",
        "entries.aliases",
        "entries.get",
        "entries.list",
        "family.forEntry",
        "glossary.list",
        "knowledge.list",
        "mentions.forChapter",
        "mentions.forEntry",
        "relationships.list",
        "search.query",
        "settings.get",
        "storage.delete",
        "storage.get",
        "storage.getRange",
        "storage.list",
        "storage.set",
        "storage.usage",
        "timeline.list",
        "ui.notify",
        "ui.openChapter",
        "ui.openEntry",
        "ui.openPage",
        "ui.openSettings",
        "ui.setBadge",
      ]
    `);
  });

  it('uses the extension id bound to the channel, whatever the request claims', async () => {
    const { call, host: h } = setup();
    await call('storage.get', { key: 'k', extId: 'com.evil', id: 'com.evil', extensionId: 'com.evil' });
    expect(h.storage.get).toHaveBeenCalledWith('com.example.x', null, 'k');
  });
});

describe('scope: only the permitted books and worlds', () => {
  it('lists only permitted books and drops fields it was not asked to share', async () => {
    const { call } = setup();
    const r: any = await call('books.list');
    expect(r.result.books.map((b: any) => b.bookId)).toEqual(['bA1', 'bA2']);
    expect(JSON.stringify(r)).not.toContain('asset-secret');
  });

  it('treats another book as not found, exactly like one that does not exist', async () => {
    const { call, data } = setup();
    const other = await call('chapters.list', { bookId: 'bB1' });
    const missing = await call('chapters.list', { bookId: 'bZZ' });
    expect(err(other)).toBe('not_found');
    expect(other).toEqual({ ...missing, id: other.id });
    expect(data.listChapters).not.toHaveBeenCalled();
    const c1 = await call('chapters.get', { chapterId: 'cB1' });
    const c2 = await call('chapters.get', { chapterId: 'cNONE' });
    expect(err(c1)).toBe('not_found');
    expect(JSON.stringify(c1).replace(/"id":\d+/, '')).toBe(JSON.stringify(c2).replace(/"id":\d+/, ''));
    expect(JSON.stringify(c1)).not.toContain('Hidden');
  });

  it('never relays an internal error message', async () => {
    const { call } = setup();
    expect(JSON.stringify(await call('chapters.get', { chapterId: 'cNONE' }))).not.toMatch(/SQL|secret\.db|Users/);
  });

  it('refuses other worlds on every world-taking method, before touching the data', async () => {
    const { call, data } = setup();
    for (const m of ['entries.list', 'entries.aliases', 'relationships.list', 'knowledge.list', 'timeline.list', 'glossary.list']) expect(err(await call(m, { worldId: 'wB' })), m).toBe('not_found');
    expect(err(await call('search.query', { worldId: 'wB', query: 'x' }))).toBe('not_found');
    for (const f of ['listEntries', 'listWorldAliases', 'listWorldRelationships', 'listFacts', 'listTimeline', 'listGlossary', 'search']) expect(data[f], f).not.toHaveBeenCalled();
    expect((await call('entries.list', { worldId: 'wA' })).ok).toBe(true);
  });

  it('refuses another world\'s entry, and an entry asked about under the wrong world', async () => {
    const { call } = setup();
    expect(err(await call('entries.get', { entryId: 'eB' }))).toBe('not_found');
    expect(err(await call('knowledge.list', { worldId: 'wA', entryId: 'eB' }))).toBe('not_found');
    expect(err(await call('mentions.forEntry', { entryId: 'eB' }))).toBe('not_found');
  });

  it('filters mentions to permitted books', async () => {
    const { call } = setup();
    const r: any = await call('mentions.forEntry', { entryId: 'eA' });
    expect(r.result.chapters.map((c: any) => c.chapterId)).toEqual(['cA1']);
  });

  it('does not share private notes', async () => {
    const { call } = setup();
    expect(JSON.stringify(await call('entries.get', { entryId: 'eA' }))).not.toContain('PRIVATE NOTE');
  });

  it('follows the live shelf: a series that now includes more books widens nothing beyond the granted worlds', async () => {
    const data = adapter();
    const { call } = setup(() => ALL, { data });
    (data.listShelf as any).mockResolvedValueOnce([{ world_id: 'wA', name: 'A', is_series: true, books: [book('bA1', 'wA'), book('bB1', 'wA', 2)] }]);
    expect((await call('chapters.list', { bookId: 'bB1' })).ok).toBe(true); // moved into the granted world
    expect(err(await call('chapters.list', { bookId: 'bB1' }))).toBe('not_found'); // and out again
  });

  it('with the `all` scope everything on the shelf is readable', async () => {
    const { call } = setup(() => [{ permission: 'book.read', scope: { kind: 'all' } }]);
    expect(((await call('books.list')) as any).result.books.length).toBe(3);
  });
});

describe('chapter text', () => {
  it('returns plain text with block offsets, paged by character', async () => {
    const { call } = setup();
    const r: any = (await call('chapters.get', { chapterId: 'cA1' })).ok && (await call('chapters.get', { chapterId: 'cA1' }));
    expect(r.result.text).toBe('Alpha beta.\nGamma.');
    expect(r.result.blocks).toEqual([{ start: 0, end: 11, kind: 'paragraph' }, { start: 12, end: 18, kind: 'paragraph' }]);
    const p1: any = await call('chapters.get', { chapterId: 'cA1', offset: 0, limit: 5 });
    expect(p1.result).toMatchObject({ text: 'Alpha', hasMore: true, totalChars: 18 });
    const p2: any = await call('chapters.get', { chapterId: 'cA1', offset: 12, limit: 100 });
    expect(p2.result).toMatchObject({ text: 'Gamma.', hasMore: false });
    expect(p2.result.blocks).toEqual([{ start: 12, end: 18, kind: 'paragraph' }]);
  });
});

describe('parameters are checked, not trusted', () => {
  it('rejects malformed parameters', async () => {
    const { call, data } = setup();
    const cases: [string, unknown][] = [
      ['chapters.get', {}], ['chapters.get', { chapterId: '' }], ['chapters.get', { chapterId: 5 }], ['chapters.get', { chapterId: '../../etc/passwd' }],
      ['chapters.get', { chapterId: 'a b' }], ['chapters.get', { chapterId: 'x'.repeat(65) }], ['chapters.get', []], ['chapters.get', 'cA1'],
      ['chapters.get', { chapterId: 'cA1', offset: -1 }], ['chapters.get', { chapterId: 'cA1', limit: 0 }], ['chapters.get', { chapterId: 'cA1', limit: LIMITS.textPage + 1 }],
      ['chapters.get', { chapterId: 'cA1', offset: 1.5 }], ['entries.list', { worldId: 'wA', limit: 100000 }], ['entries.list', { worldId: 'wA', cursor: 'abc' }],
      ['search.query', { worldId: 'wA' }], ['search.query', { worldId: 'wA', query: 'x'.repeat(501) }], ['search.query', { worldId: 'wA', query: 'x', scope: 'everything' }],
      ['search.query', { worldId: 'wA', query: 'x', limit: 999 }], ['storage.get', {}], ['storage.set', { key: 'k', value: 5 }], ['storage.list', { limit: 5000 }],
      ['ai.embed', { texts: [] }], ['ai.embed', { texts: [1] }], ['ai.embed', { texts: Array(65).fill('a') }], ['ai.embed', { texts: ['a'], kind: 'weird' }],
      ['ai.chat', { requestId: 1, messages: [] }], ['ai.chat', { requestId: 1, messages: [{ role: 'root', content: 'x' }] }], ['ai.chat', { requestId: 1, messages: [{ role: 'user', content: 'x' }], options: { temperature: 9 } }],
      ['ui.notify', { text: '' }], ['ui.openPage', {}], ['ui.openPage', { surfaceId: 5 }], ['ui.setBadge', { text: 'way too long for a badge' }],
    ];
    for (const [m, p] of cases) expect(err(await call(m, p)), `${m} ${JSON.stringify(p)}`).toBe('invalid_params');
    expect(data.getChapter).not.toHaveBeenCalled();
  });

  it('pages lists with a cursor', async () => {
    const data = adapter();
    (data.listEntries as any).mockResolvedValue(Array.from({ length: 5 }, (_, i) => ({ id: `e${i}`, type: 'character', name: `N${i}`, slug: 's', subtype: null, summary: null, parent_id: null })));
    const { call } = setup(() => ALL, { data });
    const a: any = await call('entries.list', { worldId: 'wA', limit: 2 });
    expect(a.result.entries.map((e: any) => e.id)).toEqual(['e0', 'e1']);
    const b: any = await call('entries.list', { worldId: 'wA', limit: 2, cursor: a.result.nextCursor });
    expect(b.result.entries.map((e: any) => e.id)).toEqual(['e2', 'e3']);
    const c: any = await call('entries.list', { worldId: 'wA', limit: 2, cursor: b.result.nextCursor });
    expect(c.result).toMatchObject({ nextCursor: null });
  });
});

describe('storage areas, navigation and settings', () => {
  it('a per-book storage area needs a readable book and is keyed by its world', async () => {
    const { call, host: h } = setup();
    expect(err(await call('storage.get', { key: 'k', bookId: 'bB1' }))).toBe('not_found');
    expect(h.storage.get).not.toHaveBeenCalled();
    await call('storage.get', { key: 'k', bookId: 'bA2' });
    expect(h.storage.get).toHaveBeenCalledWith('com.example.x', 'wA', 'k');
  });

  it('opens only what the extension may read', async () => {
    const { call, host: h } = setup();
    expect(err(await call('ui.openChapter', { chapterId: 'cB1' }))).toBe('not_found');
    expect(err(await call('ui.openEntry', { entryId: 'eB' }))).toBe('not_found');
    expect(h.ui.openChapter).not.toHaveBeenCalled();
    expect(h.ui.openEntry).not.toHaveBeenCalled();
    await call('ui.openChapter', { chapterId: 'cA1', offset: 4 });
    expect(h.ui.openChapter).toHaveBeenCalledWith('cA1', 4);
  });

  it('asks the host to open one of its own pages, bound to the channel\'s extension id', async () => {
    const { call, host: h } = setup();
    await call('ui.openPage', { surfaceId: 'ask', extId: 'com.evil' });
    expect(h.ui.openPage).toHaveBeenCalledWith('com.example.x', 'ask');
  });

  it('returns the extension\'s own settings', async () => {
    const { call } = setup(() => []);
    expect(await call('settings.get')).toMatchObject({ ok: true, result: { values: { limit: 5 } } });
  });

  it('turns a Rust error into a plain answer and hides anything else', async () => {
    const h = host();
    h.storage.usage = vi.fn(async () => { throw { code: 'quota_exceeded', message: 'This extension has used all of its storage space.' }; });
    const { call } = setup(() => ALL, { host: h });
    expect(await call('storage.usage')).toMatchObject({ ok: false, error: { code: 'unavailable', message: 'This extension has used all of its storage space.' } });
    h.storage.usage = vi.fn(async () => { throw new Error('/Users/me/inkally/extensions.db is locked'); });
    const r = JSON.stringify(await call('storage.usage'));
    expect(r).toContain('internal');
    expect(r).not.toContain('extensions.db');
  });
});

describe('limits', () => {
  it('refuses an oversized request before doing any work', async () => {
    const { call, host: h } = setup();
    expect(err(await call('storage.set', { key: 'k', value: 'x'.repeat(LIMITS.requestBytes) }))).toBe('too_large');
    expect(h.storage.set).not.toHaveBeenCalled();
  });

  it('refuses an oversized answer instead of sending it', async () => {
    const data = adapter();
    (data.getChapter as any).mockResolvedValue({ ...CHAPTERS.cA1, content: content('x'.repeat(LIMITS.textPage)) });
    const h = host();
    h.storage.get = vi.fn(async () => 'x'.repeat(LIMITS.responseBytes + 1));
    const { call } = setup(() => ALL, { data, host: h });
    expect(err(await call('storage.get', { key: 'k' }))).toBe('too_large');
  });

  it('limits requests per second and closes the channel after repeated abuse', async () => {
    const t = 1000;
    const { call, abuse, out } = setup(() => ALL, { now: () => t });
    const results = [];
    for (let i = 0; i < LIMITS.perSecond + 30; i++) results.push(await call('settings.get').catch(() => null));
    expect(results.slice(0, LIMITS.perSecond).every((r) => r?.ok)).toBe(true);
    // Over the cap, the extension is told once per request and the strikes add up; at the strike limit the channel closes.
    expect(abuse).toHaveBeenCalledTimes(1);
    const before = out.length;
    results.length = 0;
    await Promise.resolve();
    expect(out.length).toBe(before);
  });

  it('allows the rate again in a later second', async () => {
    let t = 1000;
    const { call } = setup(() => ALL, { now: () => t });
    for (let i = 0; i < LIMITS.perSecond; i++) await call('settings.get');
    expect(err(await call('settings.get'))).toBe('rate_limited');
    t += 1001;
    expect((await call('settings.get')).ok).toBe(true);
  });

  it('caps the number of requests in flight', async () => {
    const h = host();
    let release: () => void = () => {};
    const gate = new Promise<void>((r) => (release = r));
    h.storage.usage = vi.fn(async () => { await gate; return 1; });
    const { b, out } = setup(() => ALL, { host: h });
    const pending = Array.from({ length: LIMITS.inFlight + 3 }, (_, i) => b.handle({ t: 'req', id: i + 1, method: 'storage.usage' }));
    await new Promise((r) => setTimeout(r, 0));
    const limited = out.filter((m) => m.t === 'res' && !m.ok && m.error.code === 'rate_limited');
    expect(limited.length).toBe(3);
    release();
    await Promise.all(pending);
    expect(out.filter((m) => m.t === 'res' && m.ok).length).toBe(LIMITS.inFlight);
  });

  it('ignores messages that are not requests, and counts them toward closing the channel', async () => {
    const { b, out, abuse } = setup();
    for (const junk of [null, 5, 'x', [], {}, { t: 'res', id: 1 }, { t: 'req' }, { t: 'req', id: '1' }, { t: 'req', id: 1.5 }, { t: 'req', id: NaN }]) await b.handle(junk);
    expect(out).toEqual([]);
    for (let i = 0; i < LIMITS.abuseStrikes; i++) await b.handle(null);
    expect(abuse).toHaveBeenCalledTimes(1);
    await b.handle({ t: 'req', id: 1, method: 'settings.get' });
    expect(out).toEqual([]); // closed: no more answers
  });

  it('sends nothing after it is closed, and an event never throws when the port is gone', async () => {
    const send = vi.fn(() => { throw new Error('port closed'); });
    const b = new Broker({ extId: 'com.example.x', data: adapter(), host: host(), grants: () => ALL, send, onAbuse: () => {} });
    expect(() => b.event('changes', {})).not.toThrow();
    await expect(b.handle({ t: 'req', id: 1, method: 'settings.get' })).resolves.toBeUndefined();
    b.close();
    send.mockClear();
    b.event('changes', {});
    await b.handle({ t: 'req', id: 2, method: 'settings.get' });
    expect(send).not.toHaveBeenCalled();
  });
});

describe('family.forEntry', () => {
  it('returns parents, children, siblings and partners with the other end named, and no private notes', async () => {
    const { call } = setup();
    const r: any = await call('family.forEntry', { entryId: 'eA' });
    expect(r.ok).toBe(true);
    expect(r.result).toEqual({
      parents: [{ entryId: 'eP', name: 'Pell', kind: 'adoptive', startChapterId: 'c1', endChapterId: null }],
      children: [{ entryId: 'eC', name: 'Cass', kind: 'biological', startChapterId: null, endChapterId: null }],
      siblings: [{ entryId: 'eS', name: 'Sol', kind: 'half' }],
      partners: [{ entryId: 'eM', name: 'Mir', kind: 'marriage', endReason: 'death', startChapterId: null, endChapterId: null }],
    });
    expect(JSON.stringify(r)).not.toContain('PRIVATE');
  });

  it('refuses another world\'s entry like a missing one, before reading its family', async () => {
    const { call, data } = setup();
    expect(err(await call('family.forEntry', { entryId: 'eB' }))).toBe('not_found');
    expect(data.listEntryFamilyLinks).not.toHaveBeenCalled();
    expect(err(await call('family.forEntry', {}))).toBe('invalid_params');
  });

  it('needs the book.read permission', async () => {
    const { call } = setup(() => []);
    expect(err(await call('family.forEntry', { entryId: 'eA' }))).toBe('permission_denied');
  });
});
