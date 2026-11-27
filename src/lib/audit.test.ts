import { describe, expect, it } from 'vitest';
import {
  applyDismiss, applyRestore, applyResolved, chapterCountLabel, checkCountLabel, findingLink, focusIndexAfterRemoval,
  plural, sortFindings, summarize, summaryLine
} from './audit';
import type { AuditCheckResult, AuditFinding, AuditReport } from './types';

const f = (check: AuditFinding['check_id'], key: string, over: Partial<AuditFinding> = {}): AuditFinding => ({
  check_id: check, subject_key: key, severity: 'info', title: key, message: '', dismissed: false,
  target: { kind: 'entry', entry_id: key }, ...over
});
const check = (id: AuditCheckResult['check_id'], findings: AuditFinding[], dismissed = 0): AuditCheckResult => ({
  check_id: id, label: id, count: findings.filter((x) => !x.dismissed).length, dismissed_count: dismissed, findings
});
const report = (checks: AuditCheckResult[]): AuditReport => ({
  world_id: 'w', ran_at: '2026-01-01T00:00:00Z', checks,
  total_count: checks.reduce((n, c) => n + c.count, 0), dismissed_count: checks.reduce((n, c) => n + c.dismissed_count, 0),
  stale_dismissal_count: 0
});

describe('findingLink', () => {
  it('opens entries and the entry holding a broken wiki link in the world view', () => {
    expect(findingLink({ kind: 'entry', entry_id: 'a b' })).toMatchObject({ type: 'href', href: '/world?entry=a%20b' });
    expect(findingLink({ kind: 'timeline_event', event_id: 'ev' })).toEqual({ type: 'href', href: '/timeline', label: 'Open the timeline' });
    expect(findingLink({ kind: 'fact', fact_id: 'f 1' })).toEqual({ type: 'href', href: '/lens?mode=fact&fact=f%201', label: 'Open in the story lens' });
    expect(findingLink({ kind: 'wiki_link', entry_id: 'e1', text: 'X' })).toMatchObject({ type: 'href', href: '/world?entry=e1' });
  });
  it('sends assets to the chapter that uses them, else the entry, else nowhere', () => {
    expect(findingLink({ kind: 'asset', asset_id: 'a', entry_id: 'e', chapter_id: 'c' })).toMatchObject({ type: 'chapter', chapterId: 'c' });
    expect(findingLink({ kind: 'asset', asset_id: 'a', entry_id: 'e', chapter_id: null })).toMatchObject({ type: 'href', href: '/world?entry=e' });
    expect(findingLink({ kind: 'asset', asset_id: 'a', entry_id: null, chapter_id: null })).toBeNull();
  });
  it('links ambiguous aliases to the review and has no jump for name candidates', () => {
    expect(findingLink({ kind: 'ambiguous_review', count: 2 })).toMatchObject({ href: '/world?review=ambiguous' });
    expect(findingLink({ kind: 'name_candidate', name: 'Mira', count: 3, chapters: [] })).toBeNull();
  });
});

describe('sortFindings', () => {
  it('puts warnings first and dismissed findings last, keeping the given order otherwise', () => {
    const out = sortFindings([
      f('isolated_entry', 'b', { title: 'b' }),
      f('broken_links', 'z', { title: 'z', severity: 'warning' }),
      f('isolated_entry', 'a', { title: 'a', dismissed: true, severity: 'warning' }),
      f('isolated_entry', 'A', { title: 'A' }),
      f('broken_links', 'c', { title: 'c', severity: 'warning' })
    ]);
    expect(out.map((x) => x.subject_key)).toEqual(['z', 'c', 'b', 'A', 'a']);
  });
  it('does not mutate its input', () => {
    const input = [f('isolated_entry', 'b'), f('isolated_entry', 'a')];
    sortFindings(input);
    expect(input.map((x) => x.subject_key)).toEqual(['b', 'a']);
  });
});

describe('summaries and labels', () => {
  const r = report([
    check('broken_links', [f('broken_links', 'x', { severity: 'warning' })]),
    check('isolated_entry', [f('isolated_entry', 'a'), f('isolated_entry', 'b', { dismissed: true })], 1),
    check('date_order', [])
  ]);
  it('counts active findings by severity and ignores dismissed ones', () => {
    expect(summarize(r)).toEqual({ total: 2, warnings: 1, info: 1, dismissed: 1, checksWithFindings: 2 });
  });
  it('words the summary', () => {
    expect(summaryLine(summarize(r))).toBe('1 warning and 1 note across 2 checks.');
    expect(summaryLine(summarize(report([check('date_order', [])])))).toBe('Nothing to report.');
  });
  it('labels check counts', () => {
    expect(checkCountLabel(r.checks[0])).toBe('1 finding');
    expect(checkCountLabel(r.checks[1])).toBe('1 finding (1 dismissed)');
    expect(checkCountLabel(r.checks[2])).toBe('No findings');
    expect(plural(2, 'finding')).toBe('2 findings');
  });
  it('labels chapters with their occurrence counts', () => {
    expect(chapterCountLabel({ kind: 'chapter', number_label: '3', title: 'Ashes', count: 2 })).toBe('Chapter 3. Ashes (2)');
    expect(chapterCountLabel({ kind: 'prologue', number_label: null, title: '', count: 0 })).toBe('prologue');
  });
});

describe('local updates after dismiss, restore and resolve', () => {
  const base = report([check('isolated_entry', [f('isolated_entry', 'a'), f('isolated_entry', 'b')]), check('broken_links', [f('broken_links', 'x')])]);

  it('dismiss removes the finding and moves the counts', () => {
    const r = applyDismiss(base, 'isolated_entry', 'a', false);
    expect(r.checks[0].findings.map((x) => x.subject_key)).toEqual(['b']);
    expect([r.checks[0].count, r.checks[0].dismissed_count, r.total_count, r.dismissed_count]).toEqual([1, 1, 2, 1]);
    expect(base.checks[0].findings).toHaveLength(2); // input untouched
  });
  it('dismiss keeps the finding, flagged and last, when dismissed findings are shown', () => {
    const r = applyDismiss(base, 'isolated_entry', 'a', true);
    expect(r.checks[0].findings.map((x) => [x.subject_key, x.dismissed])).toEqual([['b', false], ['a', true]]);
    expect(r.checks[0].count).toBe(1);
  });
  it('restore brings it back as active, ahead of the still-dismissed ones', () => {
    const shown = applyDismiss(applyDismiss(base, 'isolated_entry', 'a', true), 'isolated_entry', 'b', true);
    const r = applyRestore(shown, 'isolated_entry', 'b');
    expect(r.checks[0].findings.map((x) => [x.subject_key, x.dismissed])).toEqual([['b', false], ['a', true]]);
    expect([r.checks[0].count, r.checks[0].dismissed_count]).toEqual([1, 1]);
  });
  it('unknown findings leave the report unchanged', () => {
    expect(applyDismiss(base, 'isolated_entry', 'nope', false)).toEqual(base);
    expect(applyRestore(base, 'isolated_entry', 'a')).toEqual(base);
  });
  it('resolving removes the finding without counting it as dismissed', () => {
    const r = applyResolved(base, 'broken_links', 'x');
    expect(r.checks[1].findings).toEqual([]);
    expect([r.checks[1].count, r.checks[1].dismissed_count, r.total_count, r.dismissed_count]).toEqual([0, 0, 2, 0]);
  });
});

describe('focusIndexAfterRemoval', () => {
  it('stays on the same row, clamps at the end, and falls back to the section header', () => {
    expect(focusIndexAfterRemoval(1, 3)).toBe(1);
    expect(focusIndexAfterRemoval(2, 2)).toBe(1);
    expect(focusIndexAfterRemoval(0, 0)).toBe(-1);
  });
});
