import { describe, expect, it } from 'vitest';
import { approvalFromGrants, approveAll, describeGrant, grantsFor, needsWorlds, toExtError, toggle } from './view';
import type { PermissionRequest } from './types';

const req = (permission: PermissionRequest['permission'], scope: 'all' | 'chosen' = 'all'): PermissionRequest => ({ permission, scope });

describe('approval', () => {
  const asked = [req('book.read', 'chosen'), req('book.changes'), req('storage'), req('ai'), req('ui')];

  it('starts with everything ticked but needs books chosen before it can be confirmed', () => {
    const a = approveAll(asked);
    expect(a.accepted.size).toBe(5);
    expect(needsWorlds(asked, a)).toBe(true);
    expect(needsWorlds(asked, { ...a, worlds: ['w1'] })).toBe(false);
  });

  it('gives read and changes the chosen books and everything else no scope', () => {
    const g = grantsFor(asked, { ...approveAll(asked), worlds: ['w1', 'w2'] });
    const chosen = { kind: 'chosen', worlds: ['w1', 'w2'] };
    expect(g).toEqual([
      { permission: 'book.read', scope: chosen },
      { permission: 'book.changes', scope: chosen },
      { permission: 'storage', scope: { kind: 'all' } },
      { permission: 'ai', scope: { kind: 'all' } },
      { permission: 'ui', scope: { kind: 'all' } },
    ]);
  });

  it('never grants changes a wider reach than reading, and never asks for books when none are requested', () => {
    const only = [req('book.read'), req('book.changes', 'chosen')];
    const a = { ...approveAll(only), worlds: ['w1'] };
    expect(grantsFor(only, a).find((g) => g.permission === 'book.read')!.scope).toEqual({ kind: 'all' });
    expect(grantsFor(only, a).find((g) => g.permission === 'book.changes')!.scope).toEqual({ kind: 'chosen', worlds: ['w1'] });
    expect(needsWorlds([req('storage')], approveAll([req('storage')]))).toBe(false);
  });

  it('drops changes when reading is unticked, and will not tick changes without reading', () => {
    let a = approveAll(asked);
    a = toggle(a, 'book.read');
    expect([...a.accepted].includes('book.changes')).toBe(false);
    a = toggle(a, 'book.changes');
    expect(a.accepted.has('book.changes')).toBe(false);
    a = toggle(a, 'book.read');
    a = toggle(a, 'book.changes');
    expect(a.accepted.has('book.changes')).toBe(true);
  });

  it('only grants what was ticked', () => {
    const a = toggle({ ...approveAll(asked), worlds: ['w1'] }, 'ai');
    expect(grantsFor(asked, a).map((g) => g.permission)).toEqual(['book.read', 'book.changes', 'storage', 'ui']);
  });
});

describe('wording', () => {
  it('names the chosen books', () => {
    const name = (id: string) => ({ w1: 'Ashfall' })[id] ?? id;
    expect(describeGrant({ permission: 'book.read', scope: { kind: 'chosen', worlds: ['w1'] } }, name)).toBe('Read the books you choose: Ashfall');
    expect(describeGrant({ permission: 'ai', scope: { kind: 'all' } }, name)).toContain('AI');
  });
  it('shows only plain messages from errors', () => {
    expect(toExtError({ code: 'invalid_package', message: 'That file is not an extension.' })).toEqual({ code: 'invalid_package', message: 'That file is not an extension.' });
    expect(toExtError('/Users/x/secret.db exploded').message).not.toContain('/Users');
  });
});

describe('editing', () => {
  it('starts from what is granted now, with the books of every chosen scope', () => {
    const a = approvalFromGrants([
      { permission: 'book.read', scope: { kind: 'chosen', worlds: ['w1', 'w2'] } },
      { permission: 'book.changes', scope: { kind: 'chosen', worlds: ['w2'] } },
      { permission: 'ai', scope: { kind: 'all' } },
    ]);
    expect([...a.accepted].sort()).toEqual(['ai', 'book.changes', 'book.read']);
    expect(a.worlds.sort()).toEqual(['w1', 'w2']);
    expect(approvalFromGrants([])).toEqual({ accepted: new Set(), worlds: [] });
  });
});
