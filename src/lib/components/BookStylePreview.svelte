<script lang="ts">
  // A sample page drawn with the book style (real proportions of the trim size, margins and type). Pure: props only.
  // It is an approximation of the exports: page breaks and line breaks differ in Word, EPUB and PDF.
  import type { BookLayoutSettings } from '$lib/types';
  import { fontCss, previewMetrics, sampleHeading } from '$lib/bookLayout';

  let { settings, width = 280 }: { settings: BookLayoutSettings; width?: number } = $props();

  const m = $derived(previewMetrics(settings, width));
  const heading = $derived(sampleHeading(5, 'The Long Table', settings.chapter.number_format, settings.chapter.show_title));
  const pageStyle = $derived(
    `width:${m.pageW}px;min-height:${m.pageH}px;box-sizing:border-box;` +
      `padding:${m.padTop}px ${m.padOuter}px ${m.padBottom}px ${m.padInner}px;` +
      `font-family:${fontCss(settings.body.font_family)};font-size:${m.fontPx}px;line-height:${m.lineHeight}`
  );
  const paraStyle = $derived(`margin:0 0 ${m.gapPx}px;text-indent:${m.indentPx}px`);
</script>

<figure class="preview" aria-label="Preview of a chapter page with the current settings">
  <div class="page" data-testid="preview-page" style={pageStyle}>
    <h3 data-testid="preview-heading" style={`margin:${m.dropPx}px 0 ${m.fontPx * 1.5}px;font-size:${m.headingPx}px;text-align:center;line-height:1.2`}>{heading}</h3>
    <p style={paraStyle}>The ferry left before dawn, and Aria stood at the rail until the harbour lights were small enough to cover with her thumb.</p>
    <p style={paraStyle}>“You will want to sit,” the boatman said. She did not. Behind her the water kept its own counsel, and ahead there was only the long grey line where the sea ended.</p>
    <p class="break" data-testid="preview-break" style={`margin:${m.fontPx}px 0;text-align:center;text-indent:0`}>{settings.scene_break_glyph}</p>
    <p style={paraStyle}>By noon the first of the islands rose out of the haze, low and green, and the boatman began to sing.</p>
  </div>
  <figcaption>Sample page, {settings.trim.preset === 'custom' ? 'custom size' : settings.trim.preset}, inner margin on the left.</figcaption>
</figure>

<style>
  .preview { margin: 0; }
  .page { background: #fffef9; color: #1a1a1a; border: 1px solid var(--divider); box-shadow: 0 1px 6px rgba(0, 0, 0, 0.18); overflow: hidden; }
  .page p { text-align: justify; }
  figcaption { color: var(--muted); font-size: 0.8rem; margin-top: 0.4rem; }
</style>
