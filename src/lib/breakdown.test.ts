import { describe, expect, it } from 'vitest';
import { mergePatch } from './breakdown';

describe('mergePatch', () => {
  it('combines different fields and lets later values (including null) win', () => {
    expect(mergePatch(null, { summary: 'a' })).toEqual({ summary: 'a' });
    expect(mergePatch({ summary: 'a', timeline_note: 't' }, { summary: 'b', pov_entry_id: null })).toEqual({
      summary: 'b', timeline_note: 't', pov_entry_id: null
    });
  });
  it('does not mutate its inputs', () => {
    const p = { summary: 'a' };
    mergePatch(p, { summary: 'b' });
    expect(p).toEqual({ summary: 'a' });
  });
});
