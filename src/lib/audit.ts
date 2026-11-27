import type { AuditCheckResult, AuditFinding, AuditReport, AuditTarget } from './types';
import { chapterRefLabel } from './world';

/** Where a finding's link goes: a route, or a chapter to open in the editor. */
export type AuditLink =
  | { type: 'href'; href: string; label: string }
  | { type: 'chapter'; chapterId: string; label: string };

const entryHref = (id: string) => `/world?entry=${encodeURIComponent(id)}`;

/** The jump for a finding, or null when there is nothing to jump to (name candidates are created, not opened). */
export function findingLink(t: AuditTarget): AuditLink | null {
  switch (t.kind) {
    case 'entry': return { type: 'href', href: entryHref(t.entry_id), label: 'Open entry' };
    case 'wiki_link': return { type: 'href', href: entryHref(t.entry_id), label: 'Open the entry with this link' };
    case 'asset':
      if (t.chapter_id) return { type: 'chapter', chapterId: t.chapter_id, label: 'Open chapter' };
      if (t.entry_id) return { type: 'href', href: entryHref(t.entry_id), label: 'Open entry' };
      return null;
    case 'ambiguous_review': return { type: 'href', href: '/world?review=ambiguous', label: 'Review ambiguous aliases' };
    case 'timeline_event': return { type: 'href', href: '/timeline', label: 'Open the timeline' };
    case 'fact': return { type: 'href', href: `/lens?mode=fact&fact=${encodeURIComponent(t.fact_id)}`, label: 'Open in the story lens' };
    case 'name_candidate': return null;
  }
}

/** Warnings before info, dismissed findings last; otherwise the backend's order (most frequent names first, A-Z elsewhere) is kept. */
export function sortFindings(findings: AuditFinding[]): AuditFinding[] {
  const rank = (f: AuditFinding) => (f.dismissed ? 2 : 0) + (f.severity === 'warning' ? 0 : 1);
  return findings
    .map((f, i) => ({ f, i }))
    .sort((a, b) => rank(a.f) - rank(b.f) || a.i - b.i)
    .map((x) => x.f);
}

export interface AuditSummary { total: number; warnings: number; info: number; dismissed: number; checksWithFindings: number }

/** Counts of the active findings by severity. */
export function summarize(report: AuditReport): AuditSummary {
  let warnings = 0, info = 0, checksWithFindings = 0;
  for (const c of report.checks) {
    const active = c.findings.filter((f) => !f.dismissed);
    if (active.length) checksWithFindings++;
    for (const f of active) f.severity === 'warning' ? warnings++ : info++;
  }
  return { total: warnings + info, warnings, info, dismissed: report.dismissed_count, checksWithFindings };
}

export const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** "3 findings", "No findings", with the dismissed count when it matters. */
export function checkCountLabel(c: AuditCheckResult): string {
  const base = c.count === 0 ? 'No findings' : plural(c.count, 'finding');
  return c.dismissed_count > 0 ? `${base} (${c.dismissed_count} dismissed)` : base;
}

export function summaryLine(s: AuditSummary): string {
  if (s.total === 0) return 'Nothing to report.';
  const parts = [];
  if (s.warnings) parts.push(plural(s.warnings, 'warning'));
  if (s.info) parts.push(plural(s.info, 'note'));
  return `${parts.join(' and ')} across ${plural(s.checksWithFindings, 'check')}.`;
}

function replaceCheck(report: AuditReport, checkId: string, fn: (c: AuditCheckResult) => AuditCheckResult): AuditReport {
  const checks = report.checks.map((c) => (c.check_id === checkId ? fn(c) : c));
  const total_count = checks.reduce((n, c) => n + c.count, 0);
  const dismissed_count = checks.reduce((n, c) => n + c.dismissed_count, 0);
  return { ...report, checks, total_count, dismissed_count };
}

/**
 * The report after dismissing a finding, without re-running the audit. The finding leaves the active
 * list; when dismissed findings are shown it moves to the end, flagged.
 */
export function applyDismiss(report: AuditReport, checkId: string, subjectKey: string, keepDismissed: boolean): AuditReport {
  return replaceCheck(report, checkId, (c) => {
    const f = c.findings.find((x) => x.subject_key === subjectKey && !x.dismissed);
    if (!f) return c;
    const rest = c.findings.filter((x) => x !== f);
    const findings = keepDismissed ? [...rest, { ...f, dismissed: true }] : rest;
    return { ...c, count: c.count - 1, dismissed_count: c.dismissed_count + 1, findings };
  });
}

/** The report after restoring a dismissed finding: it rejoins the active list. */
export function applyRestore(report: AuditReport, checkId: string, subjectKey: string): AuditReport {
  return replaceCheck(report, checkId, (c) => {
    const f = c.findings.find((x) => x.subject_key === subjectKey && x.dismissed);
    if (!f) return c;
    const rest = c.findings.filter((x) => x !== f);
    const active = rest.filter((x) => !x.dismissed);
    const dismissed = rest.filter((x) => x.dismissed);
    return { ...c, count: c.count + 1, dismissed_count: c.dismissed_count - 1, findings: [...active, { ...f, dismissed: false }, ...dismissed] };
  });
}

/** The report after a finding is resolved some other way (an entry was created): it simply leaves the list. */
export function applyResolved(report: AuditReport, checkId: string, subjectKey: string): AuditReport {
  return replaceCheck(report, checkId, (c) => {
    const f = c.findings.find((x) => x.subject_key === subjectKey && !x.dismissed);
    if (!f) return c;
    return { ...c, count: c.count - 1, findings: c.findings.filter((x) => x !== f) };
  });
}

/** After removing the item at `removedIndex` from a list that now has `newLength` items: where focus should go (-1 = the section header). */
export function focusIndexAfterRemoval(removedIndex: number, newLength: number): number {
  if (newLength <= 0) return -1;
  return Math.min(removedIndex, newLength - 1);
}

/** "Chapter 3. Ashes (2)" for the chapters a name occurs in. */
export function chapterCountLabel(c: { kind: string; number_label: string | null; title: string; count: number }): string {
  return c.count > 0 ? `${chapterRefLabel(c)} (${c.count})` : chapterRefLabel(c);
}

/** A readable time such as "3:42 PM" for the last-run line. */
export function formatRanAt(iso: string): string {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? '' : d.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
}
