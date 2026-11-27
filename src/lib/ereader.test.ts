import { describe, expect, it } from 'vitest';
import { clampIndex, FONT_STEPS, readerDocument, themeOf } from './ereader';

describe('ereader helpers', () => {
  it('clamps page indexes', () => {
    expect(clampIndex(-3, 5)).toBe(0);
    expect(clampIndex(9, 5)).toBe(4);
    expect(clampIndex(2, 0)).toBe(0);
    expect(clampIndex(NaN, 5)).toBe(0);
  });
  it('falls back to the light theme', () => {
    expect(themeOf('sepia').bg).toBe('#f4ecd8');
    expect(themeOf('nope').id).toBe('light');
  });
  it('builds a script-free document with a locked-down CSP', () => {
    const d = readerDocument('p{margin:0}', '<p>Hi</p>', 'dark', 130);
    expect(d).toContain("default-src 'none'");
    expect(d).toContain('<body><p>Hi</p></body>');
    expect(d).toContain('font-size: 130%');
    expect(d).toContain('#121212');
    expect(d).not.toContain('<script');
  });
  it('cannot be broken out of by a stylesheet and bounds the font size', () => {
    const d = readerDocument('a{}</style><script>x()</script>', '', 'light', 9999);
    expect(d).not.toContain('</style><script>');
    expect(d).toContain('font-size: 300%');
    expect(FONT_STEPS.length).toBeGreaterThan(3);
  });
});
