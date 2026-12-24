/**
 * The host API v1 method table. Each entry is a fixed, small function over a deliberately narrow slice of the data
 * adapter ({@link ReadAdapter}); the slice is a compile-time allowlist, so a method cannot call anything else.
 *
 * Rules every handler follows:
 * - the method name picks the handler; no part of a request becomes a command name, a path or a query fragment;
 * - an id from the request is checked against the permitted books and worlds *before its data is returned*, and a
 *   refusal looks exactly like "not found" so existence of other books is not revealed;
 * - results are shaped here (camelCase, only the fields named), never the adapter's records passed through.
 */

import type { DataAdapter } from '../data/adapter';
import type { Chapter, Entry } from '../types';
import { asParams, BrokerError, id, int, LIMITS, oneOf, optId, optStr, str, type Grant, type PermissionName } from './protocol';
import { toPlainText } from './text';

/** The only adapter methods the broker can reach. */
export type ReadAdapter = Pick<
  DataAdapter,
  | 'listShelf' | 'listChapters' | 'getChapter' | 'listEntries' | 'getEntry' | 'listWorldAliases' | 'listWorldRelationships'
  | 'listFacts' | 'listEntryKnowledge' | 'listTimeline' | 'listGlossary' | 'search' | 'entryAppearances' | 'chapterCharacters'
  | 'listEntryFamilyLinks' | 'listEntrySiblingLinks' | 'listEntryPartnerships'
>;

/**
 * What an extension may learn about local AI: whether it is ready (with the opaque index id), or which step is missing.
 * The app's own setup screen gets more (download sizes, memory, disk space, the Ollama version and download link);
 * sizes and memory would reveal which model tier this computer was given, so they never reach an extension.
 */
export function aiStatusForExtension(raw: unknown): Record<string, unknown> {
  const o = (raw && typeof raw === 'object' ? raw : {}) as Record<string, unknown>;
  const tag = (v: unknown) => (typeof v === 'string' && /^[a-z_]{1,40}$/.test(v) ? v : undefined);
  const state = tag(o.state);
  if (state === 'ready') return { state, embedding_id: typeof o.embedding_id === 'string' ? o.embedding_id.slice(0, 200) : '' };
  if (state === 'needs_setup') return { state, step: tag(o.step) ?? 'unknown' };
  return { state: 'unavailable', reason: (state === 'unavailable' ? tag(o.reason) : undefined) ?? 'unknown' };
}

/** What the host provides that is not book data: Tauri-backed services and navigation. Fixed command names live in the host. */
export interface Host {
  storage: {
    get(extId: string, world: string | null, key: string): Promise<string | null>;
    getRange(extId: string, world: string | null, key: string, offset: number, length: number): Promise<string | null>;
    set(extId: string, world: string | null, key: string, valueBase64: string): Promise<void>;
    delete(extId: string, world: string | null, key: string): Promise<boolean>;
    list(extId: string, world: string | null, prefix: string, cursor: string | null, limit: number): Promise<string[]>;
    usage(extId: string): Promise<number>;
  };
  ai: {
    status(): Promise<unknown>;
    embed(extId: string, texts: string[], kind: 'query' | 'document'): Promise<number[][]>;
    chat(extId: string, requestId: number, messages: { role: string; content: string }[], options: { temperature?: number; maxTokens?: number }, onText: (t: string) => void): Promise<unknown>;
    cancelChat(extId: string, requestId: number): Promise<void>;
  };
  settings(extId: string): Promise<Record<string, unknown>>;
  ui: {
    openChapter(chapterId: string, offset?: number): void;
    openEntry(entryId: string): void;
    openSettings(extId: string): void;
    openPage(extId: string, surfaceId: string): void;
    setBadge(extId: string, text: string | null): void;
    notify(extId: string, text: string): void;
  };
}

export interface Ctx {
  extId: string;
  data: ReadAdapter;
  host: Host;
  /** The extension's current grants; read on every call so a revoked grant stops working at once. */
  grants(): Grant[];
  emit(name: string, data: unknown): void;
}

export interface Method {
  /** The permission required, or null for the few that need none (own settings). */
  perm: PermissionName | null;
  run(ctx: Ctx, params: Record<string, unknown>): Promise<unknown>;
}

// -------------------------------------------------------------------------------------------- scope

export interface Permitted {
  worlds: Set<string>;
  /** book id -> its world id */
  books: Map<string, string>;
}

/** The worlds and books the extension may read right now, from its `book.read` grant and the live shelf. */
export async function permitted(ctx: Ctx): Promise<Permitted> {
  const g = ctx.grants().find((x) => x.permission === 'book.read');
  if (!g) throw new BrokerError('permission_denied', 'This extension does not have permission to read your books.');
  const shelf = await ctx.data.listShelf();
  const worlds = new Set<string>();
  const books = new Map<string, string>();
  for (const w of shelf) {
    if (g.scope.kind === 'chosen' && !g.scope.worlds.includes(w.world_id)) continue;
    worlds.add(w.world_id);
    for (const b of w.books) books.set(b.book_id, w.world_id);
  }
  return { worlds, books };
}

const notFound = (what: string) => new BrokerError('not_found', `That ${what} was not found.`);

async function world(ctx: Ctx, p: Record<string, unknown>, name = 'worldId'): Promise<string> {
  const w = id(p, name);
  if (!(await permitted(ctx)).worlds.has(w)) throw notFound('book or series');
  return w;
}

async function book(ctx: Ctx, p: Record<string, unknown>): Promise<string> {
  const b = id(p, 'bookId');
  if (!(await permitted(ctx)).books.has(b)) throw notFound('book');
  return b;
}

async function chapter(ctx: Ctx, chapterId: string): Promise<Chapter> {
  const pm = await permitted(ctx);
  let c: Chapter;
  try {
    c = await ctx.data.getChapter(chapterId);
  } catch {
    throw notFound('chapter');
  }
  if (!pm.books.has(c.book_id)) throw notFound('chapter');
  return c;
}

async function entry(ctx: Ctx, entryId: string): Promise<Entry> {
  const pm = await permitted(ctx);
  let e: Entry;
  try {
    e = await ctx.data.getEntry(entryId);
  } catch {
    throw notFound('entry');
  }
  if (!pm.worlds.has(e.world_id)) throw notFound('entry');
  return e;
}

// -------------------------------------------------------------------------------------------- shaping

const page = <T>(rows: T[], p: Record<string, unknown>, max = 500) => {
  const limit = int(p, 'limit', { min: 1, max, def: Math.min(200, max) });
  const start = p.cursor === undefined || p.cursor === null ? 0 : Number(str(p, 'cursor', 12));
  if (!Number.isInteger(start) || start < 0) throw new BrokerError('invalid_params', '"cursor" is not valid.');
  const items = rows.slice(start, start + limit);
  const next = start + limit < rows.length ? String(start + limit) : null;
  return { items, nextCursor: next };
};

const bookOut = (b: { book_id: string; world_id: string; title: string; subtitle: string | null; author: string | null; series_order: number; chapter_count: number; word_count: number }) => ({
  bookId: b.book_id, worldId: b.world_id, title: b.title, subtitle: b.subtitle, author: b.author, seriesOrder: b.series_order, chapterCount: b.chapter_count, wordCount: b.word_count,
});

/** The window of text asked for, checked before any data is read. */
function textWindow(p: Record<string, unknown>) {
  return {
    offset: int(p, 'offset', { min: 0, max: Number.MAX_SAFE_INTEGER, def: 0 }),
    limit: int(p, 'limit', { min: 1, max: LIMITS.textPage, def: LIMITS.textPage }),
  };
}

/** A page of text by character offset, so a long chapter never crosses the channel in one piece. */
function textPage(source: string, w: { offset: number; limit: number }) {
  const text = source.slice(w.offset, w.offset + w.limit);
  return { text, offset: w.offset, totalChars: source.length, hasMore: w.offset + text.length < source.length };
}

// -------------------------------------------------------------------------------------------- the table

const SEARCH_SCOPES = ['all', 'entries', 'chapters', 'facts'] as const;
const CHAT_ROLES = ['system', 'user', 'assistant'];
const read = (run: Method['run']): Method => ({ perm: 'book.read', run });
const uses = (perm: PermissionName, run: Method['run']): Method => ({ perm, run });

export const METHODS: Record<string, Method> = {
  // ---- book.read
  'books.list': read(async (ctx) => {
    const pm = await permitted(ctx);
    const shelf = await ctx.data.listShelf();
    return { books: shelf.filter((w) => pm.worlds.has(w.world_id)).flatMap((w) => w.books.map(bookOut)) };
  }),
  'books.get': read(async (ctx, p) => {
    const b = await book(ctx, p);
    const found = (await ctx.data.listShelf()).flatMap((w) => w.books).find((x) => x.book_id === b);
    if (!found) throw notFound('book');
    return bookOut(found);
  }),
  'chapters.list': read(async (ctx, p) => {
    const b = await book(ctx, p);
    const rows = await ctx.data.listChapters(b);
    return { chapters: rows.map((c) => ({ id: c.id, position: c.position, kind: c.kind, numberLabel: c.number_label, title: c.title, wordCount: c.word_count, status: c.status })) };
  }),
  'chapters.get': read(async (ctx, p) => {
    const chapterId = id(p, 'chapterId');
    const win = textWindow(p);
    const c = await chapter(ctx, chapterId);
    const plain = toPlainText(c.content);
    const pg = textPage(plain.text, win);
    return {
      id: c.id, bookId: c.book_id, title: c.title, kind: c.kind, numberLabel: c.number_label, status: c.status, summary: c.summary_text,
      ...pg,
      blocks: plain.blocks.filter((b) => b.end > pg.offset && b.start < pg.offset + pg.text.length).map((b) => ({ start: Math.max(b.start, pg.offset), end: Math.min(b.end, pg.offset + pg.text.length), kind: b.kind })),
    };
  }),
  'entries.list': read(async (ctx, p) => {
    const w = await world(ctx, p);
    const rows = await ctx.data.listEntries(w, (optStr(p, 'type', 20) as never) ?? null);
    const { items, nextCursor } = page(rows, p);
    return { entries: items.map((e) => ({ id: e.id, type: e.type, name: e.name, slug: e.slug, subtype: e.subtype, summary: e.summary, parentId: e.parent_id })), nextCursor };
  }),
  'entries.get': read(async (ctx, p) => {
    const entryId = id(p, 'entryId');
    const win = textWindow(p);
    const e = await entry(ctx, entryId);
    const body = toPlainText(e.body);
    // Private author notes (`notes`) are deliberately not shared.
    return {
      id: e.id, worldId: e.world_id, type: e.type, name: e.name, slug: e.slug, subtype: e.subtype, summary: e.summary, parentId: e.parent_id,
      fields: e.fields, aliases: e.aliases.map((a) => ({ alias: a.alias, kind: a.kind, caseSensitive: a.case_sensitive, ambiguous: a.ambiguous })), ...textPage(body.text, win),
    };
  }),
  'entries.aliases': read(async (ctx, p) => {
    const w = await world(ctx, p);
    const { items, nextCursor } = page(await ctx.data.listWorldAliases(w), p, 2000);
    return { aliases: items.map((a) => ({ entryId: a.entry_id, name: a.name, type: a.type, alias: a.alias, caseSensitive: a.case_sensitive, ambiguous: a.ambiguous })), nextCursor };
  }),
  // The family tree around one entry: parents, children, siblings and partners. Free-text notes on the links are private
  // author notes and are not shared; the other end is named so the extension need not read it first.
  'family.forEntry': read(async (ctx, p) => {
    const e = await entry(ctx, id(p, 'entryId'));
    const [links, siblings, partners] = await Promise.all([ctx.data.listEntryFamilyLinks(e.id), ctx.data.listEntrySiblingLinks(e.id), ctx.data.listEntryPartnerships(e.id)]);
    const range = (l: { start_chapter_id: string | null; end_chapter_id: string | null }) => ({ startChapterId: l.start_chapter_id, endChapterId: l.end_chapter_id });
    return {
      parents: links.filter((l) => !l.entry_is_parent).map((l) => ({ entryId: l.other_entry_id, name: l.other_name, kind: l.kind, ...range(l) })),
      children: links.filter((l) => l.entry_is_parent).map((l) => ({ entryId: l.other_entry_id, name: l.other_name, kind: l.kind, ...range(l) })),
      siblings: siblings.map((s) => ({ entryId: s.other_entry_id, name: s.other_name, kind: s.kind })),
      partners: partners.map((x) => ({ entryId: x.other_entry_id, name: x.other_name, kind: x.kind, endReason: x.end_reason, ...range(x) })),
    };
  }),
  'relationships.list': read(async (ctx, p) => {
    const w = await world(ctx, p);
    const { items, nextCursor } = page(await ctx.data.listWorldRelationships(w), p, 2000);
    return { relationships: items.map((r) => ({ id: r.id, fromEntryId: r.from_entry_id, toEntryId: r.to_entry_id, kind: r.kind, label: r.label, directional: r.directional, description: r.description, startChapterId: r.start_chapter_id, endChapterId: r.end_chapter_id })), nextCursor };
  }),
  'knowledge.list': read(async (ctx, p) => {
    const w = await world(ctx, p);
    const entryId = optId(p, 'entryId');
    if (entryId) {
      const e = await entry(ctx, entryId);
      if (e.world_id !== w) throw notFound('entry');
      const rows = await ctx.data.listEntryKnowledge(entryId);
      return { knowledge: rows.map((k) => ({ factId: k.fact.id, text: k.fact.text, isTrue: k.fact.is_true, stance: k.record.stance, learnedChapterId: k.record.learned_chapter_id, readerKnows: k.reader_knows })) };
    }
    const { items, nextCursor } = page(await ctx.data.listFacts(w), p, 2000);
    return { facts: items.map((f) => ({ id: f.id, text: f.text, isTrue: f.is_true, aboutEntryId: f.about_entry_id, fromChapterId: f.from_chapter_id, revealChapterId: f.reveal_chapter_id })), nextCursor };
  }),
  'timeline.list': read(async (ctx, p) => {
    const w = await world(ctx, p);
    const { items, nextCursor } = page(await ctx.data.listTimeline(w), p, 2000);
    return { events: items.map((t) => ({ id: t.id, title: t.title, summary: t.summary, label: t.label, group: t.group, fromDay: t.from_day, toDay: t.to_day, entryId: t.entry?.id ?? null, chapterId: t.chapter_id })), nextCursor };
  }),
  'glossary.list': read(async (ctx, p) => {
    const w = await world(ctx, p);
    const { items, nextCursor } = page(await ctx.data.listGlossary(w), p, 2000);
    return { terms: items.map((t) => ({ id: t.id, term: t.term, definition: t.definition })), nextCursor };
  }),
  'search.query': read(async (ctx, p) => {
    const w = await world(ctx, p);
    const q = str(p, 'query', 500);
    const r = await ctx.data.search(w, q, oneOf(p, 'scope', SEARCH_SCOPES) ?? 'all', int(p, 'limit', { min: 1, max: 50, def: 20 }));
    return {
      entries: r.entries.map((e) => ({ id: e.id, name: e.name, type: e.type, summary: e.summary, snippet: e.snippet })),
      chapters: r.chapters.map((c) => ({ chapterId: c.chapter_id, bookId: c.book_id, title: c.title, numberLabel: c.number_label, snippet: c.snippet })),
      facts: r.facts.map((f) => ({ id: f.id, snippet: f.snippet, isTrue: f.is_true, aboutEntryId: f.about_entry_id })),
    };
  }),
  'mentions.forEntry': read(async (ctx, p) => {
    const e = await entry(ctx, id(p, 'entryId'));
    const pm = await permitted(ctx);
    return { chapters: (await ctx.data.entryAppearances(e.id)).filter((a) => pm.books.has(a.book_id)).map((a) => ({ chapterId: a.chapter_id, bookId: a.book_id, title: a.title, mentionCount: a.mention_count })) };
  }),
  'mentions.forChapter': read(async (ctx, p) => {
    const c = await chapter(ctx, id(p, 'chapterId'));
    return { entries: (await ctx.data.chapterCharacters(c.id)).map((m) => ({ entryId: m.entry_id, name: m.name, type: m.type, mentionCount: m.mention_count, firstOffset: m.first_offset })) };
  }),

  // ---- storage (Rust checks the grant again on every call)
  'storage.get': uses('storage', async (ctx, p) => ({ value: await ctx.host.storage.get(ctx.extId, await storageWorld(ctx, p), key(p)) })),
  'storage.getRange': uses('storage', async (ctx, p) => ({ value: await ctx.host.storage.getRange(ctx.extId, await storageWorld(ctx, p), key(p), int(p, 'offset', { min: 0, max: 2 ** 40 }), int(p, 'length', { min: 1, max: 5 * 1024 * 1024 })) })),
  'storage.set': uses('storage', async (ctx, p) => {
    const v = p.value;
    if (typeof v !== 'string' || v.length > 7_000_000) throw new BrokerError('invalid_params', '"value" must be base64 text of at most 5 MB.');
    await ctx.host.storage.set(ctx.extId, await storageWorld(ctx, p), key(p), v);
    return {};
  }),
  'storage.delete': uses('storage', async (ctx, p) => ({ deleted: await ctx.host.storage.delete(ctx.extId, await storageWorld(ctx, p), key(p)) })),
  'storage.list': uses('storage', async (ctx, p) => ({ keys: await ctx.host.storage.list(ctx.extId, await storageWorld(ctx, p), optStr(p, 'prefix', 256) ?? '', optStr(p, 'cursor', 256) ?? null, int(p, 'limit', { min: 1, max: 1000, def: 200 })) })),
  'storage.usage': uses('storage', async (ctx) => ({ bytes: await ctx.host.storage.usage(ctx.extId) })),

  // ---- ai
  'ai.status': uses('ai', async (ctx) => aiStatusForExtension(await ctx.host.ai.status())),
  'ai.embed': uses('ai', async (ctx, p) => {
    const texts = p.texts;
    if (!Array.isArray(texts) || texts.length < 1 || texts.length > 64 || texts.some((t) => typeof t !== 'string')) throw new BrokerError('invalid_params', '"texts" must be 1 to 64 strings.');
    return { embeddings: await ctx.host.ai.embed(ctx.extId, texts as string[], oneOf(p, 'kind', ['query', 'document'] as const) ?? 'document') };
  }),
  'ai.chat': uses('ai', async (ctx, p) => {
    const requestId = int(p, 'requestId', { min: 1, max: 2 ** 31 });
    const m = p.messages;
    if (!Array.isArray(m) || m.length < 1 || m.length > 64) throw new BrokerError('invalid_params', '"messages" must be 1 to 64 messages.');
    const messages = m.map((x) => {
      const o = asParams(x);
      return { role: oneOf(o, 'role', CHAT_ROLES as never) ?? (() => { throw new BrokerError('invalid_params', 'A message needs a role.'); })(), content: str(o, 'content', 200_000) };
    });
    const o = asParams(p.options);
    const options = { temperature: o.temperature === undefined ? undefined : Number(o.temperature), maxTokens: o.maxTokens === undefined ? undefined : int(o, 'maxTokens', { min: 1, max: 8192 }) };
    if (options.temperature !== undefined && !(options.temperature >= 0 && options.temperature <= 2)) throw new BrokerError('invalid_params', '"temperature" must be between 0 and 2.');
    return ctx.host.ai.chat(ctx.extId, requestId, messages, options, (text) => ctx.emit('ai.chat.text', { requestId, text }));
  }),
  'ai.cancelChat': uses('ai', async (ctx, p) => {
    await ctx.host.ai.cancelChat(ctx.extId, int(p, 'requestId', { min: 1, max: 2 ** 31 }));
    return {};
  }),

  // ---- settings: an extension reads its own, never writes them (the user does, in the host's form)
  'settings.get': { perm: null, run: async (ctx) => ({ values: await ctx.host.settings(ctx.extId) }) },

  // ---- ui (navigation is checked against scope first, so a link can only open what the extension may read)
  'ui.openChapter': uses('ui', async (ctx, p) => {
    const c = await chapter(ctx, id(p, 'chapterId'));
    ctx.host.ui.openChapter(c.id, p.offset === undefined ? undefined : int(p, 'offset', { min: 0, max: 100_000_000 }));
    return {};
  }),
  'ui.openEntry': uses('ui', async (ctx, p) => {
    const e = await entry(ctx, id(p, 'entryId'));
    ctx.host.ui.openEntry(e.id);
    return {};
  }),
  'ui.openSettings': uses('ui', async (ctx) => {
    ctx.host.ui.openSettings(ctx.extId);
    return {};
  }),
  // Only the extension's own page surfaces can be opened; the runtime checks the id against its manifest.
  'ui.openPage': uses('ui', async (ctx, p) => {
    ctx.host.ui.openPage(ctx.extId, str(p, 'surfaceId', 64));
    return {};
  }),
  'ui.setBadge': uses('ui', async (ctx, p) => {
    ctx.host.ui.setBadge(ctx.extId, optStr(p, 'text', 8) ?? null);
    return {};
  }),
  'ui.notify': uses('ui', async (ctx, p) => {
    ctx.host.ui.notify(ctx.extId, str(p, 'text', 300));
    return {};
  }),
};

function key(p: Record<string, unknown>): string {
  return str(p, 'key', 256);
}

/** The per-book storage area, if the request names one: only for a book the extension may read. */
async function storageWorld(ctx: Ctx, p: Record<string, unknown>): Promise<string | null> {
  const b = optId(p, 'bookId');
  if (!b) return null;
  const pm = await permitted(ctx);
  const w = pm.books.get(b);
  if (!w) throw notFound('book');
  return w;
}
