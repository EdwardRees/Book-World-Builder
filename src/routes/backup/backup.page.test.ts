// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';

const api = vi.hoisted(() => ({
  backupStatus: vi.fn(async () => ({
    dir: '/data/backups',
    keep_auto: 5,
    last_auto_at: null,
    last_manual_at: null,
    backups: [
      { name: 'safety-20260301T093000Z.zip', kind: 'safety', size: 2048, created_at: '2026-03-01T09:30:00Z' },
      { name: 'auto-20260228T093000Z.zip', kind: 'auto', size: 2048, created_at: '2026-02-28T09:30:00Z' },
      { name: 'pre-restore-20260227T093000Z.zip', kind: 'pre-restore', size: 2048, created_at: '2026-02-27T09:30:00Z' }
    ]
  })),
  legacyFind: vi.fn(async () => null)
}));
vi.mock('$lib/data', () => ({ data: api }));
vi.mock('$lib/data/wasm', () => ({ webCore: {} }));
vi.mock('$lib/stores/web.svelte', () => ({ web: { active: false } }));
vi.mock('$lib/stores/manuscript.svelte', () => ({ manuscript: { book: null, flush: vi.fn(async () => {}) } }));
vi.mock('$app/navigation', () => ({ beforeNavigate: vi.fn() }));
vi.mock('$lib/dialogs', () => ({ open: vi.fn(), save: vi.fn() }));
import Page from './+page.svelte';

let app: ReturnType<typeof mount> | undefined;
afterEach(() => { if (app) unmount(app); app = undefined; document.body.innerHTML = ''; });
const settle = async () => { for (let i = 0; i < 8; i++) { await tick(); await Promise.resolve(); } flushSync(); };

describe('Backup page (desktop)', () => {
  it('lists safety backups, labelled Safety, next to the automatic and pre-restore ones', async () => {
    app = mount(Page, { target: document.body });
    await settle();
    const types = [...document.querySelectorAll('tbody tr td:first-of-type')].map((td) => td.textContent!.trim());
    expect(types).toEqual(['Safety', 'Automatic', 'Before a restore']);
    expect(document.querySelectorAll('tbody button')).toHaveLength(3);
  });
});
