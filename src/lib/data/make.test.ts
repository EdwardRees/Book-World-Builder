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
  it('previewJoin sends bookId and targetWorldId', async () => {
    const { invoke, data } = setup();
    await data.previewJoin('b1', 'w1');
    expect(invoke).toHaveBeenCalledWith('preview_join_cmd', { bookId: 'b1', targetWorldId: 'w1' });
  });
  it('joinSeries sends choices and the series name (null by default)', async () => {
    const { invoke, data } = setup();
    const choices = [{ incoming_id: 'e1', merge_into: null }, { incoming_id: 'e2', merge_into: 'e9' }];
    await data.joinSeries('b1', 'w1', choices);
    expect(invoke).toHaveBeenCalledWith('join_series_cmd', { bookId: 'b1', targetWorldId: 'w1', choices, newSeriesName: null });
    await data.joinSeries('b1', 'w1', [], 'The Saga');
    expect(invoke).toHaveBeenLastCalledWith('join_series_cmd', { bookId: 'b1', targetWorldId: 'w1', choices: [], newSeriesName: 'The Saga' });
  });
  it('checkJoin sends the same arguments as joinSeries (series name null by default)', async () => {
    const { invoke, data } = setup();
    const choices = [{ incoming_id: 'e1', merge_into: 'e9' }];
    await data.checkJoin('b1', 'w1', choices);
    expect(invoke).toHaveBeenCalledWith('check_join_cmd', { bookId: 'b1', targetWorldId: 'w1', choices, newSeriesName: null });
    await data.checkJoin('b1', 'w1', [], 'The Saga');
    expect(invoke).toHaveBeenLastCalledWith('check_join_cmd', { bookId: 'b1', targetWorldId: 'w1', choices: [], newSeriesName: 'The Saga' });
  });
  it('leaveSeries sends bookId', async () => {
    const { invoke, data } = setup();
    await data.leaveSeries('b1');
    expect(invoke).toHaveBeenCalledWith('leave_series_cmd', { bookId: 'b1' });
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

describe('board layering adapter methods', () => {
  it('reorderBoardItems calls reorder_board_items_cmd with the board, ids and operation', async () => {
    const invoke = vi.fn().mockResolvedValue([]);
    const data = makeAdapter(invoke);
    await data.reorderBoardItems('b1', ['a', 'b'], 'front');
    expect(invoke).toHaveBeenCalledWith('reorder_board_items_cmd', { boardId: 'b1', ids: ['a', 'b'], op: 'front' });
  });
});
