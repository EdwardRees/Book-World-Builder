/** Browser-side helpers for exporting the family tree (these need a DOM; the pure parts are in family.ts). */

/** The live SVG as markup (XML, with the namespace). */
export function serializeSvg(svg: SVGSVGElement): string {
  return new XMLSerializer().serializeToString(svg);
}

/** Resolves a CSS custom property to its current computed value on the page root. */
export function cssVariable(name: string): string | undefined {
  const v = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return v || undefined;
}

/**
 * Rasterises a standalone SVG document to PNG and returns the base64 of the bytes (no data: prefix).
 * `scale` doubles the pixel density by default so the image stays sharp when embedded in a page.
 */
export async function svgToPngBase64(svgText: string, width: number, height: number, scale = 2): Promise<string> {
  const url = URL.createObjectURL(new Blob([svgText], { type: 'image/svg+xml;charset=utf-8' }));
  try {
    const img = new Image();
    img.decoding = 'async';
    await new Promise<void>((resolve, reject) => {
      img.onload = () => resolve();
      img.onerror = () => reject(new Error('The tree could not be drawn as an image.'));
      img.src = url;
    });
    // very large trees: keep the canvas inside what browsers allow
    const limit = 8192;
    const k = Math.min(scale, limit / Math.max(width, height, 1));
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(width * k));
    canvas.height = Math.max(1, Math.round(height * k));
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('This view cannot create images.');
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
    const png = canvas.toDataURL('image/png');
    const comma = png.indexOf(',');
    if (!png.startsWith('data:image/png') || comma < 0) throw new Error('The tree could not be saved as a PNG.');
    return png.slice(comma + 1);
  } finally {
    URL.revokeObjectURL(url);
  }
}
