// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import type { BoardItem, BoardItemUpdate, BoardLink } from '$lib/types';
import { reactive } from '$lib/testing/reactive.svelte';
import BoardInspector from './BoardInspector.svelte';
import BoardList from './BoardList.svelte';

const item = (id: string, over: Partial<BoardItem> = {}): BoardItem => ({
  id, board_id: 'b', kind: 'note', x: 10, y: 20, width: 200, height: 160, z: 0, text: id, color: 'yellow', entry_id: null, entry_name: null,
  entry_type: null, entry_slug: null, entry_summary: null, asset_id: null, asset_alt: null, asset_width: null, asset_height: null, ...over
});
const items = [
  item('a', { text: 'Alpha' }), item('b', { text: 'Beta', y: 300 }),
  item('c', { kind: 'entry', entry_id: 'e', entry_name: 'Aria', entry_type: 'character', entry_slug: 'aria', y: 600 }), item('d', { text: 'Delta', y: 900 })
];
const links: BoardLink[] = [{ id: 'l1', board_id: 'b', from_item_id: 'a', to_item_id: 'b', label: 'rivals' }];

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

function setup(over: Record<string, unknown> = {}) {
  const log = { update: [] as BoardItemUpdate[], front: 0, connect: [] as [string, string | null][], disconnect: [] as string[], label: [] as [string, string | null][], req: 0, cancel: 0, confirm: 0 };
  const props = reactive({
    item: items[0], items, links, confirmDelete: false,
    onupdate: (p: BoardItemUpdate) => log.update.push(p), onfront: () => log.front++,
    onconnect: (to: string, l: string | null) => log.connect.push([to, l]), ondisconnect: (id: string) => log.disconnect.push(id),
    onlabel: (id: string, l: string | null) => log.label.push([id, l]), onrequestdelete: () => log.req++,
    oncanceldelete: () => log.cancel++, onconfirmdelete: () => log.confirm++, ...over
  });
  app = mount(BoardInspector, { target: document.body, props });
  flushSync();
  return { log, props };
}
const field = (label: string) => [...document.querySelectorAll('label')].find((l) => l.textContent!.trim().startsWith(label))!.querySelector('input,select,textarea') as HTMLInputElement;
const change = (el: HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement, v: string, ev = 'change') => { el.value = v; el.dispatchEvent(new Event(ev, { bubbles: true })); flushSync(); };
const button = (text: string) => [...document.querySelectorAll('button')].find((b) => b.textContent!.trim().startsWith(text))!;

describe('BoardInspector', () => {
  it('moves and resizes through form fields, clamping to the allowed range', () => {
    const { log } = setup();
    expect(field('X').value).toBe('10');
    change(field('X'), '-55.5');
    change(field('Y'), '1e9');
    change(field('Width'), '10');
    change(field('Height'), '5000');
    change(field('Height'), '160'); // unchanged: no update
    expect(log.update).toEqual([{ x: -55.5 }, { y: 100000 }, { width: 40 }, { height: 2000 }]);
    expect(field('Width').value).toBe('40');
  });

  it('puts the old value back when a field is emptied or not a number', () => {
    const { log } = setup();
    change(field('X'), '');
    change(field('Width'), 'abc');
    expect(log.update).toEqual([]);
    expect(field('X').value).toBe('10');
    expect(field('Width').value).toBe('200');
  });

  it('edits text, colour and stacking', () => {
    const { log } = setup();
    expect(field('Text').value).toBe('Alpha');
    change(field('Text'), 'New words\nline 2', 'input');
    change(field('Text'), '   ', 'input');
    change(field('Colour'), 'pink');
    change(field('Colour'), '');
    button('Bring to front').click();
    expect(log.update).toEqual([{ text: 'New words\nline 2' }, { text: null }, { color: 'pink' }, { color: null }]);
    expect(log.front).toBe(1);
  });

  it('uses "Caption" for entry cards and offers a link to the entry', () => {
    setup({ item: items[2] });
    expect(document.body.textContent).toContain('Caption');
    expect(document.querySelector('a')!.getAttribute('href')).toBe('/wiki/aria');
    expect(document.querySelector('h2')!.textContent).toBe('Entry card: Aria');
  });

  it('connects to another item with an optional label and only offers unconnected items', () => {
    const { log } = setup();
    const sel = field('Connect to') as unknown as HTMLSelectElement;
    expect([...sel.options].map((o) => o.textContent)).toEqual(['Choose an item', 'Entry card: Aria', 'Note: Delta']); // Beta is already connected
    expect(button('Connect').disabled).toBe(true);
    change(sel, 'd');
    change(field('Label (optional)'), '  ally ', 'input');
    expect(button('Connect').disabled).toBe(false);
    button('Connect').click();
    flushSync();
    expect(log.connect).toEqual([['d', 'ally']]);
    expect(sel.value).toBe('');
    expect(field('Label (optional)').value).toBe('');
  });

  it('lists existing connections with labels, and disconnects or relabels them', () => {
    const { log } = setup();
    expect(document.body.textContent).toContain('To Beta');
    expect(field('Label').value).toBe('rivals');
    change(field('Label'), 'enemies');
    change(field('Label'), '  ');
    expect(log.label).toEqual([['l1', 'enemies'], ['l1', null]]);
    button('Disconnect from Beta').click();
    expect(log.disconnect).toEqual(['l1']);
  });

  it('says so when nothing is connected or nothing is left to connect to', () => {
    setup({ item: items[3] });
    expect(document.body.textContent).toContain('Not connected to anything');
    unmount(app!); document.body.innerHTML = '';
    setup({ item: items[0], items: [items[0]], links: [] });
    expect(document.body.textContent).toContain('nothing else on the board');
  });

  it('asks before deleting, says what goes with the item, and can be cancelled', () => {
    const { log, props } = setup();
    button('Delete note').click();
    expect(log.req).toBe(1);
    props.confirmDelete = true;
    flushSync();
    expect(document.querySelector('[role=alert]')!.textContent).toContain('Delete this note and its connection?');
    button('Cancel').click();
    button('Yes, delete').click();
    expect([log.cancel, log.confirm]).toEqual([1, 1]);
    unmount(app!); document.body.innerHTML = '';
    setup({ item: items[2], confirmDelete: true });
    expect(document.querySelector('[role=alert]')!.textContent).toContain('The entry itself is kept.');
  });
});

describe('BoardList', () => {
  function listSetup(selectedId: string | null = null) {
    const log = { select: [] as string[], disconnect: [] as string[] };
    app = mount(BoardList, { target: document.body, props: { items, links, selectedId, onselect: (id: string) => log.select.push(id), ondisconnect: (id: string) => log.disconnect.push(id) } });
    flushSync();
    return log;
  }

  it('lists every item in reading order with type, position and connection count', () => {
    listSetup('b');
    const rows = [...document.querySelectorAll('tbody tr')].map((r) => [...r.querySelectorAll('th,td')].map((c) => c.textContent!.trim().replace(/\s+/g, ' ')));
    expect(rows).toEqual([
      ['Alpha', 'Note', '10, 20', '1', 'Select'],
      ['Beta', 'Note', '10, 300', '1', 'Selected'],
      ['Aria', 'Entry card (character)', '10, 600', '0', 'Select'],
      ['Delta', 'Note', '10, 900', '0', 'Select']
    ]);
    expect(document.querySelector('tbody a')!.getAttribute('href')).toBe('/wiki/aria');
    expect(document.querySelector('table')!.getAttribute('aria-labelledby')).toBe('items-h');
  });

  it('selects items and disconnects connections without a pointer', () => {
    const log = listSetup();
    button('Select').click();
    expect(log.select).toEqual(['a']);
    expect(document.querySelector('ul li')!.textContent).toContain('Alpha → Beta (rivals)');
    button('Disconnect').click();
    expect(log.disconnect).toEqual(['l1']);
  });

  it('has helpful empty states', () => {
    app = mount(BoardList, { target: document.body, props: { items: [], links: [], selectedId: null, onselect: () => {}, ondisconnect: () => {} } });
    flushSync();
    expect(document.body.textContent).toContain('This board is empty');
    expect(document.body.textContent).toContain('Nothing is connected yet');
  });
});
