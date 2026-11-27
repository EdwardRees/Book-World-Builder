// Pure helpers for the e-reader preview: themes, font-size steps and the sandboxed document that wraps the
// exporter's HTML and CSS. No Tauri, stores or DOM here.

export type ReaderTheme = 'light' | 'sepia' | 'dark';
export const THEMES: { id: ReaderTheme; label: string; bg: string; fg: string }[] = [
  { id: 'light', label: 'Light', bg: '#ffffff', fg: '#1a1a1a' },
  { id: 'sepia', label: 'Sepia', bg: '#f4ecd8', fg: '#5b4636' },
  { id: 'dark', label: 'Dark', bg: '#121212', fg: '#d8d8d8' }
];
export const FONT_STEPS = [80, 90, 100, 115, 130, 150, 175, 200] as const;
export const DEFAULT_FONT_INDEX = 2;

export const clampIndex = (i: number, len: number): number => Math.max(0, Math.min(Math.max(0, len - 1), Math.trunc(i) || 0));

export function themeOf(id: string) {
  return THEMES.find((t) => t.id === id) ?? THEMES[0];
}

/** Keeps stylesheet text from closing its own <style> element. */
const safeCss = (css: string) => css.replace(/<\/style/gi, '<\\/style');

/**
 * A complete HTML document for a sandboxed iframe (`srcdoc`, no `allow-scripts`): the exporter's stylesheet, the
 * reader's theme and size on top, and a CSP that forbids scripts, remote loads and frames.
 */
export function readerDocument(css: string, html: string, theme: ReaderTheme, fontPercent: number): string {
  const t = themeOf(theme);
  const size = Math.max(50, Math.min(300, Math.round(fontPercent)));
  const dark = theme === 'dark' ? 'img { opacity: 0.85; }' : '';
  const reader =
    `html { font-size: ${size}%; } body { background: ${t.bg}; color: ${t.fg}; padding: 1em 0 3em; } ` +
    `div.thread p.msg { color: #111; } div.letter { border-left-color: ${t.fg}; } ${dark}`;
  return (
    `<!doctype html><html><head><meta charset="utf-8">` +
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">` +
    `<meta name="viewport" content="width=device-width, initial-scale=1">` +
    `<style>${safeCss(css)}</style><style>${reader}</style></head><body>${html}</body></html>`
  );
}
