/**
 * "Suggest from accent": derive the accent-related colours of a theme from one picked colour and the theme's
 * current page colours, nudged until they pass WCAG AA. Pure: no DOM, no stores. The result is only a proposal;
 * the editor shows it and, if the user agrees, writes it into the draft (nothing is saved by this).
 */
import { contrastRatio, parseColor, toHex, type Rgba } from './contrast';

export interface PaletteInput {
  /** The colour the user picked (hex or rgb()). */
  pick: string;
  /** The theme's page background, text colour and (optional) card/sidebar background. */
  bg: string;
  fg: string;
  surface?: string;
}

export interface PaletteSuggestion {
  /** The variables to set: --accent (also used for links), --accent-soft (selection), --m-character (mention highlight). */
  variables: { '--accent': string; '--accent-soft': string; '--m-character': string };
  /** Contrast ratios of what was produced, for display. */
  ratios: { accentOnPage: number; accentOnCards: number | null; textOnSelection: number | null };
  /** True when the picked colour had to be darkened or lightened to pass. */
  adjusted: boolean;
}

export const AA_TEXT = 4.5;
export const UI_MIN = 3;

const BLACK: Rgba = { r: 0, g: 0, b: 0, a: 1 };
const WHITE: Rgba = { r: 255, g: 255, b: 255, a: 1 };

/** Linear blend of two opaque colours; `t` is the share of `b` (0 gives `a`, 1 gives `b`). */
export function mix(a: Rgba, b: Rgba, t: number): Rgba {
  const k = (x: number, y: number) => Math.round(x + (y - x) * t);
  return { r: k(a.r, b.r), g: k(a.g, b.g), b: k(a.b, b.b), a: 1 };
}

const ratio = (a: Rgba, b: Rgba) => contrastRatio(toHex(a), toHex(b)) as number;

/**
 * The smallest shift of `c` toward black or white (whichever the background contrasts with more) that makes it
 * pass `ok`. Returns `c` unchanged when it already passes. Keeps the hue as far as possible.
 */
function nudge(c: Rgba, bg: Rgba, ok: (c: Rgba) => boolean): Rgba {
  if (ok(c)) return c;
  const toward = ratio(BLACK, bg) >= ratio(WHITE, bg) ? BLACK : WHITE;
  for (let i = 1; i <= 100; i++) {
    const n = mix(c, toward, i / 100);
    if (ok(n)) return n;
  }
  return toward;
}

/** The suggestion, or null when the pick, background or text colour cannot be parsed. */
export function suggestFromAccent(input: PaletteInput): PaletteSuggestion | null {
  const pick = parseColor(input.pick);
  const bg = parseColor(input.bg);
  const fg = parseColor(input.fg);
  const surface = input.surface ? parseColor(input.surface) : null;
  if (!pick || !bg || !fg) return null;
  const page = { ...bg, a: 1 };
  const start = { ...pick, a: 1 };

  // The accent is text and link colour on the page and the button label sits on it (4.5:1 either way); it is
  // also a control edge on cards (3:1).
  const accentOk = (c: Rgba) => ratio(c, page) >= AA_TEXT && (!surface || ratio(c, surface) >= UI_MIN);
  const accent = nudge(start, page, accentOk);

  // Selection background: a light tint of the accent in the page colour, kept pale enough for body text (4.5:1).
  let t = 0.16;
  let soft = mix(page, accent, t);
  while (t > 0 && ratio(fg, soft) < AA_TEXT) {
    t = Math.max(0, t - 0.02);
    soft = mix(page, accent, t);
  }

  const accentHex = toHex(accent);
  return {
    variables: { '--accent': accentHex, '--accent-soft': toHex(soft), '--m-character': accentHex },
    ratios: {
      accentOnPage: ratio(accent, page),
      accentOnCards: surface ? ratio(accent, surface) : null,
      textOnSelection: ratio(fg, soft)
    },
    adjusted: accentHex !== toHex(start)
  };
}
