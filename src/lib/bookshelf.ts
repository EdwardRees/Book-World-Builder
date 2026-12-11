import { contrastRatio, parseColor, toHex } from '$lib/themes/contrast';

/** The home page view: books as a shelf of spines, or the manage list. */
export type HomeView = 'shelf' | 'manage';

export function parseHomeView(v: string | undefined | null): HomeView {
  return v === 'manage' ? 'manage' : 'shelf';
}

function hash(s: string): number {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

function hslToHex(h: number, s: number, l: number): string {
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    const v = l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(v * 255).toString(16).padStart(2, '0');
  };
  return `#${f(0)}${f(8)}${f(4)}`;
}

/** A stable muted spine colour for a book id, with whichever of white or near-black text reads better on it. */
export function spineColors(bookId: string): { bg: string; fg: string } {
  const h = hash(bookId);
  const hue = h % 360;
  const sat = 0.35 + ((h >>> 9) % 20) / 100; // 0.35 - 0.54
  let light = 0.24 + ((h >>> 14) % 15) / 100; // 0.24 - 0.38
  // Bright hues (yellow, green) can still be too light for white text: darken until it reads.
  for (;;) {
    const bg = hslToHex(hue, sat, light);
    const rgb = parseColor(bg);
    const bgHex = rgb ? toHex(rgb) : bg;
    const white = contrastRatio('#ffffff', bgHex) ?? 0;
    const dark = contrastRatio('#111111', bgHex) ?? 0;
    if (Math.max(white, dark) >= 4.5 || light <= 0.05) {
      return { bg: bgHex, fg: white >= dark ? '#ffffff' : '#111111' };
    }
    light -= 0.02;
  }
}
