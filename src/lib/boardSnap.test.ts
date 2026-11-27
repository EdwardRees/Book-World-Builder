import { describe, expect, it } from 'vitest';
import { DEFAULT_SNAP, guidesFor, isSnapping, nearest, parseSnap, snapMove, snapResize, toGrid } from './boardSnap';
import type { Box } from './boardResize';

const box = (x: number, y: number, width = 100, height = 50): Box => ({ x, y, width, height });
const off = { grid: false, gridSize: 20, guides: false };
const guides = { grid: false, gridSize: 20, guides: true };
const grid = { grid: true, gridSize: 20, guides: false };
const both = { grid: true, gridSize: 20, guides: true };

describe('helpers', () => {
  it('finds the nearest target within the threshold', () => {
    expect(nearest([10], [13, 8], 5)).toBe(-2);
    expect(nearest([10, 100], [12, 98], 5)).toBe(2);
    expect(nearest([10], [20], 5)).toBeNull();
    expect(nearest([], [1], 5)).toBeNull();
    expect(nearest([5], [], 5)).toBeNull();
  });

  it('measures the distance to the grid', () => {
    expect(toGrid(23, 20)).toBe(-3);
    expect(toGrid(31, 20)).toBe(9);
    expect(toGrid(-9, 20)).toBe(9); // the nearest line is 0
    expect(toGrid(-11, 20)).toBe(-9); // the nearest line is -20
    expect(toGrid(40, 20)).toBe(0);
  });

  it('knows when snapping is on', () => {
    expect(isSnapping(off)).toBe(false);
    expect(isSnapping(grid) && isSnapping(guides)).toBe(true);
  });

  it('reads settings from untrusted storage, falling back field by field', () => {
    expect(parseSnap(null)).toEqual(DEFAULT_SNAP);
    expect(parseSnap('x')).toEqual(DEFAULT_SNAP);
    expect(parseSnap({ grid: true, gridSize: 25.4, guides: false })).toEqual({ grid: true, gridSize: 25, guides: false });
    expect(parseSnap({ grid: 'yes', gridSize: 'big', guides: 1 })).toEqual(DEFAULT_SNAP);
    expect(parseSnap({ gridSize: 1 }).gridSize).toBe(5);
    expect(parseSnap({ gridSize: 99999 }).gridSize).toBe(200);
    expect(parseSnap({ gridSize: NaN }).gridSize).toBe(20);
  });
});

describe('snapMove', () => {
  const other = box(300, 100); // x 300..400, centre 350; y 100..150, centre 125

  it('does nothing when snapping is off', () => {
    expect(snapMove(box(303, 101), [other], off, 6)).toEqual({ dx: 0, dy: 0, guides: [] });
  });

  it('pulls a near edge onto another item\'s edge and draws a guide', () => {
    const r = snapMove(box(303, 400), [other], guides, 6);
    expect(r.dx).toBe(-3);
    expect(r.dy).toBe(0);
    // Edge, centre and edge line up (the boxes are the same width), each as a line spanning both boxes.
    expect(r.guides).toEqual([{ axis: 'x', pos: 300, from: 100, to: 450 }, { axis: 'x', pos: 350, from: 100, to: 450 }, { axis: 'x', pos: 400, from: 100, to: 450 }]);
  });

  it('aligns centres as well as edges', () => {
    // The dragged box (100 wide) is centred on x = 352 -> 350.
    const r = snapMove(box(302, 400), [other], guides, 6);
    expect(r.dx).toBe(-2); // left edge to 300 (distance 2) beats the centre (distance 2): same pull either way
    const c = snapMove(box(285, 400, 130, 50), [other], guides, 6);
    expect(c.dx).toBe(0); // centre 350 already on the other centre
    expect(c.guides.some((g) => g.axis === 'x' && g.pos === 350)).toBe(true);
  });

  it('snaps both axes independently, and the right edge to the left edge', () => {
    const r = snapMove(box(195, 97), [other], guides, 6); // right edge 295 -> 300? 5 away; top 97 -> 100
    expect(r).toMatchObject({ dx: 5, dy: 3 });
  });

  it('leaves an item alone that is farther than the threshold', () => {
    expect(snapMove(box(310, 160), [other], guides, 6)).toMatchObject({ dx: 0, dy: 0 });
    expect(snapMove(box(310, 160), [other], guides, 6).guides).toEqual([]);
  });

  it('the threshold is in board units, so the caller scales it with the zoom', () => {
    expect(snapMove(box(310, 400), [other], guides, 6).dx).toBe(0);
    expect(snapMove(box(310, 400), [other], guides, 12).dx).toBe(-10);
  });

  it('snaps the top-left corner to the grid', () => {
    expect(snapMove(box(23, 31), [], grid, 6)).toMatchObject({ dx: -3, dy: 9 });
    expect(snapMove(box(-9, 0), [], grid, 6)).toMatchObject({ dx: 9, dy: 0 });
    expect(snapMove(box(-11, 0), [], grid, 6)).toMatchObject({ dx: -9, dy: 0 });
  });

  it('with both on, a guide wins over the grid on that axis and the grid fills in the other', () => {
    const r = snapMove(box(303, 137), [other], both, 6);
    expect(r.dx).toBe(-3); // x: the guide (an edge 3 from the other item's edge)
    expect(r.dy).toBe(3); // y: nothing within 6, so the grid takes over: top 137 -> 140
    expect(snapMove(box(307, 137), [other], both, 6).dx).toBe(-7); // 7 away is not a guide: the grid line 300
    const guideWins = snapMove(box(1003, 124), [other], both, 6);
    expect(guideWins.dx).toBe(-3); // no guide on x: grid 1003 -> 1000
    expect(guideWins.dy).toBe(1); // y: top 124 is 1 from the other item's centre line 125 (a guide), not the grid line at 120
  });
});

describe('guidesFor', () => {
  it('lists the lines where edges or centres coincide, spanning both boxes', () => {
    const g = guidesFor(box(0, 0), [box(0, 200)]);
    expect(g).toContainEqual({ axis: 'x', pos: 0, from: 0, to: 250 });
    expect(g).toContainEqual({ axis: 'x', pos: 50, from: 0, to: 250 });
    expect(g).toContainEqual({ axis: 'x', pos: 100, from: 0, to: 250 });
    expect(guidesFor(box(0, 0), [box(500, 500)])).toEqual([]);
    expect(guidesFor(box(0, 0), [])).toEqual([]);
  });
});

describe('snapResize', () => {
  const other = box(300, 100);

  it('pulls only the dragged edges, and keeps the opposite edges fixed', () => {
    const r = snapResize(box(100, 100), 'e', [other], guides, 6); // right edge 200: nothing near; try near 300
    expect(r.box).toEqual(box(100, 100));
    const e = snapResize(box(100, 100, 197, 50), 'e', [other], guides, 6); // right 297 -> 300
    expect(e.box).toEqual(box(100, 100, 200, 50));
    const w = snapResize(box(305, 100, 95, 50), 'w', [other], guides, 6); // left 305 -> 300, right stays 400
    expect(w.box).toEqual(box(300, 100, 100, 50));
    const n = snapResize(box(100, 103, 100, 47), 'n', [other], guides, 6); // top 103 -> 100, bottom stays 150
    expect(n.box).toEqual(box(100, 100, 100, 50));
  });

  it('snaps a corner on both axes', () => {
    const r = snapResize(box(100, 100, 197, 47), 'se', [other], guides, 6);
    expect(r.box).toEqual(box(100, 100, 200, 50));
  });

  it('snaps the dragged edge to the grid', () => {
    const r = snapResize(box(100, 100, 123, 77), 'se', [], grid, 6);
    expect(r.box).toEqual(box(100, 100, 120, 80));
  });

  it('does not snap into a size below the minimum', () => {
    const r = snapResize(box(100, 100, 45, 50), 'e', [box(130, 400)], guides, 6); // right 145 -> 130 would be 30 wide
    expect(r.box.width).toBe(45);
  });

  it('does nothing when snapping is off', () => {
    expect(snapResize(box(100, 100, 197, 47), 'se', [other], off, 6)).toEqual({ box: box(100, 100, 197, 47), guides: [] });
  });
});
