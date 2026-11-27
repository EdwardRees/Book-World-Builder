import type { BookLayoutSettings } from '$lib/types';

/** The built-in defaults (as returned by the backend when nothing is saved). */
export const defaultLayout = (): BookLayoutSettings => ({
  trim: { preset: 'trade', width_mm: 152, height_mm: 229 },
  margins: { inner_mm: 20, outer_mm: 15, top_mm: 20, bottom_mm: 20 },
  body: { font_family: 'Georgia', font_size_pt: 11, line_height: 1.4, paragraph_style: 'indent' },
  scene_break_glyph: '* * *',
  chapter: { number_format: 'number', show_title: true, new_page: true, drop_mm: 20 },
  matter: {
    title_page: true,
    copyright: { include: false, text: '' }, dedication: { include: false, text: '' }, epigraph: { include: false, text: '' },
    acknowledgements: { include: false, text: '' }, about_author: { include: false, text: '' }
  }
});
