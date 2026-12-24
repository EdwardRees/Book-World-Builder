import type { AiErrorInfo, AiStatus, ChatModelInfo, ModelRole, PullEvent } from './types';

/** Decimal units, as disk and download sizes are quoted: 9,550,500,107 is "9.6 GB". */
export function formatBytes(n: number): string {
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
  if (n >= 1e6) return `${Math.round(n / 1e6)} MB`;
  return `${Math.max(1, Math.round(n / 1e3))} KB`;
}

/** Whole percent, never above 100 and never going backwards from a rounding quirk. */
export function percent(done: number, total: number): number {
  if (!(total > 0)) return 0;
  return Math.max(0, Math.min(100, Math.floor((done / total) * 100)));
}

/** Milliseconds between status checks while the screen is waiting for the user to do something outside the app. */
export function pollInterval(s: AiStatus | null): number | null {
  if (!s || s.state !== 'needs_setup') return null;
  return s.step === 'download_models' ? null : 2000;
}

const ROLE_WORDS: Record<ModelRole, string> = { embedding: 'the reading model', chat: 'the answering model' };

export function progressLine(e: Extract<PullEvent, { kind: 'progress' }>): string {
  if (e.phase === 'preparing') return 'Getting ready…';
  const which = ROLE_WORDS[e.role];
  if (e.phase === 'verifying') return `Checking ${which}…`;
  return `Downloading ${which}…`;
}

/** Anything a rejected call can carry, reduced to a message and optional details. */
export function toErrorInfo(e: unknown): AiErrorInfo {
  if (e && typeof e === 'object' && 'message' in e && typeof (e as AiErrorInfo).message === 'string') {
    const x = e as AiErrorInfo;
    return { code: String(x.code ?? 'internal'), message: x.message, detail: x.detail };
  }
  return { code: 'internal', message: 'Something went wrong with the local AI.', detail: typeof e === 'string' ? e : undefined };
}

/** What the download sentence should say about disk space. */
export function diskNote(total: number, free: number | null): { enough: boolean; text: string } {
  if (free == null) return { enough: true, text: `It needs about ${formatBytes(total)} of free disk space.` };
  const enough = free >= total + total / 10 + 1.1e9;
  return enough
    ? { enough, text: `It needs about ${formatBytes(total)} of free disk space; you have ${formatBytes(free)}.` }
    : { enough, text: `It needs about ${formatBytes(total)} of free disk space, and only ${formatBytes(free)} is free. Free up some space, then try again.` };
}

export function chatModelLabel(m: ChatModelInfo): string {
  return `${m.tag} (${formatBytes(m.size_bytes)})${m.recommended ? ', recommended for this computer' : ''}`;
}
