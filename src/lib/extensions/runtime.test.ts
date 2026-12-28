import { describe, expect, it, vi } from 'vitest';
import { ExtensionRuntime } from './runtime';
import { observed, onDataChange } from './observe';
import type { ChangeKind } from './changes';
import type { ExtensionInfo } from './types';
import type { FrameSession } from './session';

const info = (id: string, over: Partial<ExtensionInfo> = {}): ExtensionInfo => ({
  id, name: id, version: '1.0.0', pending_version: null, enabled: true, source: 'file', last_error: null,
  manifest: { id, name: id, version: '1.0.0', description: '', author: '', api_version: 1, min_app_version: null, entry: 'index.html', permissions: [], contributes: { surfaces: [], settings: [] } },
  grants: [{ permission: 'book.changes', scope: { kind: 'all' } }, { permission: 'ui', scope: { kind: 'all' } }], ...over,
});

function make(list: ExtensionInfo[]) {
  let infos = list;
  let fire: (k: readonly ChangeKind[]) => void = () => {};
  const nav = { openChapter: vi.fn(), openEntry: vi.fn(), openSettings: vi.fn(), openPage: vi.fn() };
  const rt = new ExtensionRuntime({
    list: async () => infos, data: {} as never, host: {} as never, nav,
    onDataChange: (fn) => ((fire = fn), () => {}), changeWindowMs: 10,
  });
  const session = () => { const events: unknown[] = []; return { s: { event: (n: string, d: unknown) => events.push([n, d]) } as unknown as FrameSession, events }; };
  return { rt, nav, fire: (k: ChangeKind[]) => fire(k), set: (x: ExtensionInfo[]) => (infos = x), session };
}
const wait = (ms = 30) => new Promise((r) => setTimeout(r, ms));

describe('runtime', () => {
  it('reads grants live and gives a switched-off extension none', async () => {
    const t = make([info('a.x'), info('b.x', { enabled: false })]);
    await t.rt.refresh();
    expect(t.rt.grants('a.x')).toHaveLength(2);
    expect(t.rt.grants('b.x')).toEqual([]);
    expect(t.rt.grants('nobody')).toEqual([]);
    expect(t.rt.enabled().map((i) => i.id)).toEqual(['a.x']);
  });

  it('sends one coalesced changes event, only to extensions holding book.changes', async () => {
    const t = make([info('a.x'), info('b.x', { grants: [{ permission: 'ui', scope: { kind: 'all' } }] })]);
    await t.rt.refresh();
    const a = t.session(), b = t.session();
    t.rt.track('a.x', a.s);
    t.rt.track('b.x', b.s);
    t.fire(['chapter']);
    t.fire(['entry', 'chapter']);
    await wait();
    expect(a.events).toEqual([['changes', { kinds: ['chapter', 'entry'] }]]);
    expect(b.events).toEqual([]);
  });

  it('stops sending once the grant is revoked, and once a session is forgotten', async () => {
    const t = make([info('a.x')]);
    await t.rt.refresh();
    const a = t.session();
    const forget = t.rt.track('a.x', a.s);
    t.set([info('a.x', { grants: [] })]);
    await t.rt.refresh();
    t.fire(['book']);
    await wait();
    expect(a.events).toEqual([]);
    t.set([info('a.x')]);
    await t.rt.refresh();
    forget();
    t.fire(['book']);
    await wait();
    expect(a.events).toEqual([]);
  });

  it('resync reaches listeners immediately', async () => {
    const t = make([info('a.x')]);
    await t.rt.refresh();
    const a = t.session();
    t.rt.track('a.x', a.s);
    t.rt.resync();
    expect(a.events).toEqual([['changes', { resync: true }]]);
  });

  it('keeps a badge only for an enabled extension, and drops it when switched off', async () => {
    const t = make([info('a.x')]);
    await t.rt.refresh();
    let sent: unknown;
    const broker = t.rt.brokerFor('a.x')((m) => (sent = m), () => {});
    expect(broker).toBeTruthy();
    const ui = (t.rt as unknown as { ui(): { setBadge(i: string, x: string | null): void } }).ui();
    ui.setBadge('a.x', '3');
    ui.setBadge('ghost.x', '9');
    expect([...t.rt.badges]).toEqual([['a.x', '3']]);
    t.set([info('a.x', { enabled: false })]);
    await t.rt.refresh();
    expect(t.rt.badges.size).toBe(0);
    void sent;
  });

  it('opens only the extension\'s own enabled page surfaces', async () => {
    const withSurfaces = (id: string, over: Partial<ExtensionInfo> = {}) => {
      const i = info(id, over);
      i.manifest.contributes.surfaces = [{ id: 'panel', type: 'panel', title: 'P', icon: 'search' }, { id: 'ask', type: 'page', title: 'A', icon: 'search' }];
      return i;
    };
    const t = make([withSurfaces('a.x'), withSurfaces('b.x', { enabled: false })]);
    await t.rt.refresh();
    const ui = (t.rt as unknown as { ui(): { openPage(i: string, s: string): void } }).ui();
    ui.openPage('a.x', 'ask');
    expect(t.nav.openPage).toHaveBeenCalledWith('a.x', 'ask');
    for (const [e, s] of [['a.x', 'panel'], ['a.x', 'nope'], ['b.x', 'ask'], ['ghost.x', 'ask']]) expect(() => ui.openPage(e!, s!)).toThrow();
    expect(t.nav.openPage).toHaveBeenCalledTimes(1);
  });

  it('keeps only the last few notices', async () => {
    const t = make([info('a.x')]);
    await t.rt.refresh();
    const ui = (t.rt as unknown as { ui(): { notify(i: string, x: string): void } }).ui();
    for (let i = 0; i < 8; i++) ui.notify('a.x', `n${i}`);
    expect(t.rt.notices.map((n) => n.text)).toEqual(['n3', 'n4', 'n5', 'n6', 'n7']);
  });
});

describe('observed data', () => {
  it('reports writes to listeners and never lets a listener break a save', async () => {
    const seen: string[] = [];
    const off = onDataChange((_k, m) => seen.push(m));
    onDataChange(() => { throw new Error('boom'); });
    const adapter = observed({ listShelf: async () => [], deleteEntry: async (_id: string) => 'ok' });
    await adapter.listShelf();
    expect(await adapter.deleteEntry('e1')).toBe('ok');
    expect(seen).toEqual(['deleteEntry']);
    off();
  });
});
