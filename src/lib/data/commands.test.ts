import { describe, expect, it } from 'vitest';

/** Every invoke('name') in the adapter must be registered in generate_handler!, and every registered command used. */
describe('Tauri command registration', () => {
  const [adapter] = Object.values(import.meta.glob<string>('./make.ts', { query: '?raw', import: 'default', eager: true }));
  const [lib] = Object.values(import.meta.glob<string>('../../../src-tauri/src/lib.rs', { query: '?raw', import: 'default', eager: true }));
  const invoked = new Set([...adapter.matchAll(/invoke\('([a-z_0-9]+)'/g)].map((m) => m[1]));
  const block = lib.slice(lib.indexOf('generate_handler!['), lib.indexOf(']', lib.indexOf('generate_handler![')));
  const registered = new Set([...block.matchAll(/^\s+([a-z_0-9]+),/gm)].map((m) => m[1]));

  it('registers every command the adapter invokes', () => {
    expect([...invoked].filter((n) => !registered.has(n))).toEqual([]);
  });
  it('has no registered command the adapter never calls', () => {
    expect([...registered].filter((n) => !invoked.has(n))).toEqual([]);
  });
  it('includes the book commands', () => {
    for (const n of ['get_book', 'list_books_cmd', 'create_book_cmd', 'reorder_books_cmd', 'book_delete_impact_cmd', 'delete_book_cmd', 'set_active_book_cmd']) {
      expect(registered.has(n)).toBe(true);
    }
  });
  it('includes the board commands', () => {
    for (const n of ['list_boards_cmd', 'get_board_cmd', 'move_board_items_cmd', 'create_board_link_cmd', 'boards_for_entry_cmd', 'delete_board_items_cmd', 'reorder_board_items_cmd', 'restore_board_items_cmd', 'set_board_link_direction_cmd']) expect(registered.has(n)).toBe(true);
  });
  it('includes the sibling commands', () => {
    for (const n of ['create_sibling_link_cmd', 'update_sibling_link_cmd', 'delete_sibling_link_cmd', 'list_entry_sibling_links_cmd', 'suggest_entry_siblings_cmd']) expect(registered.has(n)).toBe(true);
  });
  it('includes the graph and family layout commands', () => {
    for (const n of ['list_view_layout_cmd', 'save_view_layout_cmd', 'reset_view_layout_cmd']) expect(registered.has(n)).toBe(true);
  });
  it('includes the book state and series bible commands', () => {
    for (const n of ['list_entry_book_states_cmd', 'list_book_states_cmd', 'upsert_book_state_cmd', 'delete_book_state_cmd', 'series_bible_cmd']) expect(registered.has(n)).toBe(true);
  });
  it('includes the story lens commands', () => {
    for (const n of ['list_facts_cmd', 'create_fact_cmd', 'update_fact_cmd', 'delete_fact_cmd', 'create_knowledge_cmd', 'update_knowledge_cmd', 'delete_knowledge_cmd', 'list_entry_knowledge_cmd', 'character_knowledge_cmd', 'fact_knowers_cmd', 'irony_gaps_cmd']) expect(registered.has(n)).toBe(true);
  });
  it('includes the book layout (style settings) commands', () => {
    for (const n of ['get_book_layout_cmd', 'update_book_layout_cmd', 'reset_book_layout_cmd']) expect(registered.has(n)).toBe(true);
  });
  it('includes the export commands', () => {
    for (const n of ['export_docx_cmd', 'export_odt_cmd', 'export_epub_cmd', 'epub_preview_cmd', 'print_document_cmd', 'open_print_window_cmd', 'print_window_cmd', 'wiki_site_preview_cmd', 'export_wiki_site_cmd', 'set_entry_reveal_cmd']) expect(registered.has(n)).toBe(true);
  });
  it('includes the theme editor commands', () => {
    for (const n of ['save_theme_cmd', 'delete_theme_cmd', 'import_theme_json_cmd', 'import_theme_file_cmd', 'get_theme_json_cmd', 'export_theme_file_cmd']) expect(registered.has(n)).toBe(true);
  });
  it('includes the transfer commands', () => {
    for (const n of ['export_transfer_cmd', 'inspect_transfer_cmd', 'import_transfer_cmd']) expect(registered.has(n)).toBe(true);
  });
  it('includes the chapter overview command', () => {
    expect(registered.has('list_chapter_overview_cmd')).toBe(true);
  });
  it('includes the timeline commands', () => {
    for (const n of ['list_calendars_cmd', 'list_timeline_cmd', 'set_life_dates_cmd', 'entry_age_cmd']) expect(registered.has(n)).toBe(true);
  });
  it('passes the whole-family flag to the family graph command as wholeFamily', () => {
    expect(adapter).toMatch(/invoke\('get_family_graph_cmd', \{[^}]*\bwholeFamily\b[^}]*\}/);
  });
});
