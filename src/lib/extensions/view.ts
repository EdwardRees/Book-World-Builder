/** Plain-language wording and the small decisions behind the Extensions page, kept out of the components so they can be tested. */
import type { Grant, PermissionName, Scope } from './protocol';
import type { ExtErrorInfo, PermissionRequest } from './types';

export function describePermission(p: PermissionName, scope: 'all' | 'chosen'): string {
  switch (p) {
    case 'book.read':
      return scope === 'chosen' ? 'Read the books you choose' : 'Read all of your books';
    case 'book.changes':
      return 'Be told when those books change';
    case 'storage':
      return 'Save its own data on this computer';
    case 'ai':
      return 'Use the AI model that runs on this computer';
    case 'ui':
      return 'Open chapters and entries, show a badge, and show short messages';
  }
}

export function describeGrant(g: Grant, worldName: (id: string) => string): string {
  const base = describePermission(g.permission, g.scope.kind);
  return g.scope.kind === 'chosen' && g.permission === 'book.read' ? `${base}: ${g.scope.worlds.map(worldName).join(', ') || 'none yet'}` : base;
}

export interface Approval {
  /** Permissions the person has ticked. */
  accepted: Set<PermissionName>;
  /** Worlds ticked for the `chosen` scope of book.read. */
  worlds: string[];
}

/** Everything asked for, ticked, with no worlds chosen yet. */
export function approveAll(requests: PermissionRequest[]): Approval {
  return { accepted: new Set(requests.map((r) => r.permission)), worlds: [] };
}

/** `book.changes` only makes sense with `book.read`, so unticking read drops it too. */
export function toggle(a: Approval, p: PermissionName): Approval {
  const accepted = new Set(a.accepted);
  if (accepted.has(p)) {
    accepted.delete(p);
    if (p === 'book.read') accepted.delete('book.changes');
  } else if (p !== 'book.changes' || accepted.has('book.read')) {
    accepted.add(p);
  }
  return { ...a, accepted };
}

/** True when a ticked permission that asks for chosen books still needs the person to pick at least one. */
export function needsWorlds(requests: PermissionRequest[], a: Approval): boolean {
  return requests.some((r) => (r.permission === 'book.read' || r.permission === 'book.changes') && r.scope === 'chosen' && a.accepted.has(r.permission)) && a.worlds.length === 0;
}

export function grantsFor(requests: PermissionRequest[], a: Approval): Grant[] {
  const chosen: Scope = { kind: 'chosen', worlds: [...a.worlds] };
  const readChosen = requests.some((r) => r.permission === 'book.read' && r.scope === 'chosen');
  return requests
    .filter((r) => a.accepted.has(r.permission))
    .map((r) => {
      // book.changes follows book.read: it may never reach more than reading does, so it takes the narrower of the two.
      const narrow = r.scope === 'chosen' || (r.permission === 'book.changes' && readChosen);
      return { permission: r.permission, scope: (r.permission === 'book.read' || r.permission === 'book.changes') && narrow ? chosen : ({ kind: 'all' } as Scope) };
    });
}

export function toExtError(e: unknown): ExtErrorInfo {
  if (e && typeof e === 'object' && 'message' in e && typeof (e as ExtErrorInfo).message === 'string') {
    const x = e as ExtErrorInfo;
    return { code: String(x.code ?? 'internal'), message: x.message };
  }
  return { code: 'internal', message: 'Something went wrong with that extension.' };
}

/** The approval that matches what an installed extension has been granted now, for editing. */
export function approvalFromGrants(grants: Grant[]): Approval {
  const worlds = new Set<string>();
  for (const g of grants) if (g.scope.kind === 'chosen') g.scope.worlds.forEach((w) => worlds.add(w));
  return { accepted: new Set(grants.map((g) => g.permission)), worlds: [...worlds] };
}
