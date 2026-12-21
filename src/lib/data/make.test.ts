import { describe, expect, it, vi } from 'vitest';
import { makeAdapter } from './make';

describe('series adapter methods', () => {
  const setup = () => {
    const invoke = vi.fn().mockResolvedValue(null);
    return { invoke, data: makeAdapter(invoke) };
  };

  it('listShelf calls list_shelf_cmd', async () => {
    const { invoke, data } = setup();
    await data.listShelf();
    expect(invoke).toHaveBeenCalledWith('list_shelf_cmd');
  });
  it('createStandaloneBook sends title, subtitle and author (null by default)', async () => {
    const { invoke, data } = setup();
    await data.createStandaloneBook('Solo');
    expect(invoke).toHaveBeenCalledWith('create_standalone_book_cmd', { title: 'Solo', subtitle: null, author: null });
    await data.createStandaloneBook('Solo', 'Sub', 'Me');
    expect(invoke).toHaveBeenLastCalledWith('create_standalone_book_cmd', { title: 'Solo', subtitle: 'Sub', author: 'Me' });
  });
  it('nameSeries sends worldId and name', async () => {
    const { invoke, data } = setup();
    await data.nameSeries('w1', 'The Saga');
    expect(invoke).toHaveBeenCalledWith('name_series_cmd', { worldId: 'w1', name: 'The Saga' });
  });
  it('safetyBackup calls safety_backup_cmd and resolves to the file name it wrote', async () => {
    const { invoke, data } = setup();
    invoke.mockResolvedValueOnce('safety-20260301T093000Z.zip');
    await expect(data.safetyBackup()).resolves.toBe('safety-20260301T093000Z.zip');
    expect(invoke).toHaveBeenCalledWith('safety_backup_cmd');
  });
  it('purgeOrphanAssets calls purge_orphan_assets_cmd and resolves to nothing', async () => {
    const { invoke, data } = setup();
    invoke.mockResolvedValueOnce({ removed: 3, kept: 2 });
    await expect(data.purgeOrphanAssets()).resolves.toBeUndefined();
    expect(invoke).toHaveBeenCalledWith('purge_orphan_assets_cmd');
  });
});
