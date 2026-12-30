// @vitest-environment jsdom
import { afterEach, describe, expect, it } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import type { BoardItem, BoardItemUpdate, BoardLink } from '$lib/types';
import { reactive } from '$lib/testing/reactive.svelte';
import BoardInspector from './BoardInspector.svelte';
import BoardList from './BoardList.svelte';
import BoardMultiInspector from './BoardMultiInspector.svelte';

const item = (id: string, over: Partial<BoardItem> = {}): BoardItem => ({
  id, board_id: 'b', kind: 'note', x: 10, y: 20, width: 200, height: 160, z: 0, pinned: false, text: id, color: 'yellow', entry_id: null, entry_name: null,
  entry_type: null, entry_slug: null, entry_summary: null, asset_id: null, asset_alt: null, asset_width: null, asset_height: null, ...over
});
const items = [
  item('a', { text: 'Alpha' }), item('b', { text: 'Beta', y: 300 }),
  item('c', { kind: 'entry', entry_id: 'e', entry_name: 'Aria', entry_type: 'character', entry_slug: 'aria', y: 600 }), item('d', { text: 'Delta', y: 900 })
];
const links: BoardLink[] = [{ id: 'l1', board_id: 'b', from_item_id: 'a', to_item_id: 'b', label: 'rivals', direction: 'forward' }];

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });

function setup(over: Record<string, unknown> = {}) {
  const log = { update: [] as BoardItemUpdate[], layer: [] as string[], pin: [] as boolean[], connect: [] as [string, string | null, string][], disconnect: [] as string[], label: [] as [string, string | null][], req: 0, cancel: 0, confirm: 0 };
  const props = reactive({
    item: items[0], items, links, confirmDelete: false,
    onupdate: (p: BoardItemUpdate) => log.update.push(p), onlayer: (op: string) => log.layer.push(op), onpin: (v: boolean) => log.pin.push(v),
    onconnect: (to: string, l: string | null, d: string) => log.connect.push([to, l, d]), ondisconnect: (id: string) => log.disconnect.push(id),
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
    expect(log.layer).toEqual(['front']);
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
    expect(log.connect).toEqual([['d', 'ally', 'none']]);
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

describe('BoardInspector arrowheads', () => {
  it('offers the arrowheads of each connection by the names of the items they point at', () => {
    const dirs: [string, string][] = [];
    setup({ ondirection: (id: string, d: string) => dirs.push([id, d]) });
    const sel = [...document.querySelectorAll('li label')].find((l) => l.textContent!.trim().startsWith('Arrowheads'))!.querySelector('select')!;
    expect(sel.value).toBe('forward');
    expect([...sel.options].map((o) => o.textContent)).toEqual(['No arrowheads', 'Arrow towards Beta', 'Arrow towards Alpha', 'Arrows at both ends']);
    change(sel as unknown as HTMLSelectElement, 'both');
    expect(dirs).toEqual([['l1', 'both']]);
  });

  it('the same connection reads the same from the other end', () => {
    setup({ item: items[1] });
    const sel = [...document.querySelectorAll('li label')].find((l) => l.textContent!.trim().startsWith('Arrowheads'))!.querySelector('select')!;
    expect([...sel.options].map((o) => o.textContent)).toEqual(['No arrowheads', 'Arrow towards Beta', 'Arrow towards Alpha', 'Arrows at both ends']);
  });

  it('the connect form has an arrowheads choice that names the chosen target and is passed on', () => {
    const { log } = setup({ item: items[3] });
    change(field('Connect to'), 'a');
    const sel = [...document.querySelectorAll('.connect label')].find((l) => l.textContent!.trim().startsWith('Arrowheads'))!.querySelector('select')!;
    expect([...sel.options].map((o) => o.textContent)).toEqual(['No arrowheads', 'Arrow towards Alpha', 'Arrow towards Delta', 'Arrows at both ends']);
    change(sel as unknown as HTMLSelectElement, 'back');
    button('Connect').click();
    expect(log.connect).toEqual([['a', null, 'back']]);
  });
});

describe('BoardInspector pin and layers', () => {
  it('has a "Pin in place" checkbox that reflects and changes the pin', () => {
    const { log, props } = setup();
    const box = field('Pin in place');
    expect(box.checked).toBe(false);
    box.click();
    flushSync();
    expect(log.pin).toEqual([true]);
    props.item = { ...items[0], pinned: true };
    flushSync();
    expect(field('Pin in place').checked).toBe(true);
    field('Pin in place').click();
    expect(log.pin).toEqual([true, false]);
  });

  it('offers the four layer actions, which keep working on a pinned item', () => {
    const { log } = setup({ item: { ...items[0], pinned: true } });
    for (const t of ['Bring to front', 'Bring forward', 'Send backward', 'Send to back']) {
      expect(button(t).disabled).toBe(false);
      button(t).click();
    }
    expect(log.layer).toEqual(['front', 'forward', 'backward', 'back']);
  });

  it('locks position, size and delete while pinned, and says how to unlock', () => {
    setup({ item: { ...items[0], pinned: true } });
    for (const l of ['X', 'Y', 'Width', 'Height']) expect(field(l).disabled).toBe(true);
    expect(button('Delete note').disabled).toBe(true);
    expect(document.querySelector('.inspector')!.textContent).toContain('Unpin to delete');
    expect(field('Text').disabled).toBe(false);
    expect(field('Colour').disabled).toBe(false);
  });

  it('leaves the fields and delete enabled when not pinned', () => {
    setup();
    for (const l of ['X', 'Y', 'Width', 'Height']) expect(field(l).disabled).toBe(false);
    expect(button('Delete note').disabled).toBe(false);
  });
});

describe('BoardMultiInspector', () => {
  function multi(selected: BoardItem[], over: Record<string, unknown> = {}) {
    const log = { color: [] as (string | null)[], layer: [] as string[], pin: [] as boolean[], clear: 0, req: 0, cancel: 0, confirm: 0 };
    app = mount(BoardMultiInspector, {
      target: document.body,
      props: {
        items: selected, linkCount: 0, confirmDelete: false, oncolor: (c: string | null) => log.color.push(c), onlayer: (op: string) => log.layer.push(op), onpin: (v: boolean) => log.pin.push(v), onclear: () => log.clear++,
        onrequestdelete: () => log.req++, oncanceldelete: () => log.cancel++, onconfirmdelete: () => log.confirm++, ...over
      }
    });
    flushSync();
    return log;
  }

  it('pins everything selected, then offers to unpin once all are pinned; layer buttons apply to the selection', () => {
    const log = multi([items[0], { ...items[1], pinned: true }]);
    button('Pin all').click();
    expect(log.pin).toEqual([true]);
    unmount(app!); app = undefined; document.body.innerHTML = '';
    const again = multi([{ ...items[0], pinned: true }, { ...items[1], pinned: true }]);
    expect(document.body.textContent).not.toContain('Pin all');
    button('Unpin all').click();
    expect(again.pin).toEqual([false]);
    for (const t of ['Bring to front', 'Bring forward', 'Send backward', 'Send to back']) button(t).click();
    expect(again.layer).toEqual(['front', 'forward', 'backward', 'back']);
  });

  it('shows a count and the names, and sets one colour for all', () => {
    const log = multi([items[0], items[1], items[3]]);
    expect(document.querySelector('h2')!.textContent).toBe('3 items selected');
    expect([...document.querySelectorAll('.names li')].map((l) => l.textContent)).toEqual(['Alpha', 'Beta', 'Delta']);
    const sel = field('Colour for all');
    expect(sel.value).toBe('yellow'); // all the same
    change(sel, 'green');
    change(sel, '');
    expect(log.color).toEqual(['green', null]);
  });

  it('shows "Mixed" when the colours differ, and never reports it as a colour', () => {
    const log = multi([items[0], item('z', { color: 'blue' })]);
    const sel = field('Colour for all');
    expect(sel.value).toBe('mixed');
    expect([...(sel as unknown as HTMLSelectElement).options].find((o) => o.value === 'mixed')!.disabled).toBe(true);
    change(sel, 'mixed');
    expect(log.color).toEqual([]);
  });

  it('lists the first names and counts the rest', () => {
    multi(Array.from({ length: 10 }, (_, i) => item(`n${i}`, { text: `Note ${i}` })));
    expect(document.querySelectorAll('.names li')).toHaveLength(9);
    expect(document.querySelector('.names li:last-child')!.textContent).toBe('and 2 more');
  });

  it('asks before deleting, says what goes with them, and can be cancelled', () => {
    const log = multi([items[0], items[1]], { linkCount: 2 });
    button('Delete 2 items').click();
    expect(log.req).toBe(1);
    unmount(app!); app = undefined; document.body.innerHTML = '';
    const again = multi([items[0], items[1]], { linkCount: 2, confirmDelete: true });
    expect(document.querySelector('[role=alert]')!.textContent).toContain('Delete these 2 items and their 2 connections?');
    button('Yes, delete').click();
    button('Cancel').click();
    expect([again.confirm, again.cancel]).toEqual([1, 1]);
  });

  it('can clear the selection', () => {
    const log = multi([items[0], items[1]]);
    button('Clear selection').click();
    expect(log.clear).toBe(1);
  });
});

describe('BoardList', () => {
  function listSetup(selectedIds: string[] = []) {
    const log = { select: [] as string[][], disconnect: [] as string[] };
    app = mount(BoardList, { target: document.body, props: { items, links, selectedIds, onselectset: (ids: string[]) => log.select.push(ids), ondisconnect: (id: string) => log.disconnect.push(id) } });
    flushSync();
    return log;
  }

  it('lists every item in reading order with type, position and connection count', () => {
    listSetup(['b']);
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
    expect(log.select).toEqual([['a']]);
    expect(document.querySelector('ul[aria-labelledby=links-h] li')!.textContent).toContain('Alpha → Beta (rivals)');
    button('Disconnect').click();
    expect(log.disconnect).toEqual(['l1']);
  });

  it('"Select items…" has a checkbox per item, Select all and Clear selection', () => {
    const log = listSetup(['a']);
    const boxes = [...document.querySelectorAll<HTMLInputElement>('fieldset input[type=checkbox]')];
    expect(document.querySelector('fieldset legend')!.textContent).toBe('Select items…');
    expect(boxes.map((b) => b.checked)).toEqual([true, false, false, false]);
    expect(boxes.map((b) => b.closest('label')!.textContent!.trim())).toEqual(['Alpha (note)', 'Beta (note)', 'Aria (entry card)', 'Delta (note)']);
    boxes[2].click(); // adds to the selection
    expect(log.select.at(-1)).toEqual(['a', 'c']);
    boxes[0].click(); // removes it again
    expect(log.select.at(-1)).toEqual([]);
    button('Select all').click();
    expect(log.select.at(-1)).toEqual(['a', 'b', 'c', 'd']);
    button('Clear selection').click();
    expect(log.select.at(-1)).toEqual([]);
    expect(document.querySelector('fieldset .hint')!.textContent).toContain('1 selected');
  });

  it('has helpful empty states', () => {
    app = mount(BoardList, { target: document.body, props: { items: [], links: [], selectedIds: [], onselectset: () => {}, ondisconnect: () => {} } });
    flushSync();
    expect(document.body.textContent).toContain('This board is empty');
    expect(document.body.textContent).toContain('Nothing is connected yet');
  });
});
