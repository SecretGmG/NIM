// The board the reader draws, as plain values: dots with positions and lines
// through them. Every edit returns a new board, so undo keeps old ones.
// No DOM and no engine here; this runs under node (test/play-model.test.mjs).
//
//   board = { dots: [{ id, x, y }], lines: [[id, …]], next }
//
// Positions are in board units: neighbouring dots of a preset are 1 apart.
// A line is a sorted list of at least two distinct dot ids. A dot on no line
// can always be taken on its own.

/** The engine labels dots 0–127, so a board holds at most this many. */
export const MAX_DOTS = 128;

export const emptyBoard = () => ({ dots: [], lines: [], next: 0 });

/** Rounds a coordinate to a tenth of a unit, so links stay short. */
export const snap = (v) => Math.round(v * 10) / 10;

const sortedIds = (ids) => [...new Set(ids)].sort((a, b) => a - b);
const sameLine = (a, b) => a.length === b.length && a.every((id, i) => id === b[i]);

export function dot(board, id) {
  return board.dots.find((d) => d.id === id);
}

/** Adds a dot at (x, y); returns { board, id } or { error } when the board is full. */
export function addDot(board, x, y) {
  if (board.dots.length >= MAX_DOTS) {
    return { error: `A board can have at most ${MAX_DOTS} dots, because the solver numbers dots 0 to 127.` };
  }
  const id = board.next;
  return { board: { ...board, dots: [...board.dots, { id, x: snap(x), y: snap(y) }], next: id + 1 }, id };
}

/** Moves dots: `moves` maps id → [x, y]. */
export function moveDots(board, moves) {
  return {
    ...board,
    dots: board.dots.map((d) => (moves.has(d.id) ? { id: d.id, x: snap(moves.get(d.id)[0]), y: snap(moves.get(d.id)[1]) } : d)),
  };
}

/** Adds a line through `ids`; returns { board, index } or { error }. */
export function addLine(board, ids) {
  const line = sortedIds(ids);
  if (line.length < 2) return { error: 'A line needs at least two dots.' };
  if (line.some((id) => !dot(board, id))) return { error: 'That dot is no longer on the board.' };
  if (board.lines.some((other) => sameLine(other, line))) return { error: 'There is already a line through exactly these dots.' };
  return { board: { ...board, lines: [...board.lines, line] }, index: board.lines.length };
}

export function removeLine(board, index) {
  return { ...board, lines: board.lines.filter((_, i) => i !== index) };
}

/** Removes dots and shrinks the lines through them; lines left with fewer than two dots, or equal to an earlier one, go. */
export function removeDots(board, ids) {
  const gone = new Set(ids);
  const lines = [];
  for (const line of board.lines) {
    const kept = line.filter((id) => !gone.has(id));
    if (kept.length >= 2 && !lines.some((other) => sameLine(other, kept))) lines.push(kept);
  }
  return { ...board, dots: board.dots.filter((d) => !gone.has(d.id)), lines };
}

/** Identifies the game a board describes: same dots and lines, wherever they are drawn. */
export function topologyKey(board) {
  return `${board.dots.map((d) => d.id).join(',')}|${board.lines.map((l) => l.join(',')).join(';')}`;
}

/** A board from the engine's view of a preset (see boardData in js/lib/engine.js). */
export function fromEngineData({ labels, lines, xy }) {
  if (labels.length > MAX_DOTS) throw new Error(`at most ${MAX_DOTS} dots`);
  const id = new Map(labels.map((label, i) => [label, i]));
  const xs = labels.map((l) => xy[2 * l]);
  const ys = labels.map((l) => xy[2 * l + 1]);
  // Centre the drawing on the origin.
  const cx = (Math.min(...xs) + Math.max(...xs)) / 2;
  const cy = (Math.min(...ys) + Math.max(...ys)) / 2;
  let board = {
    dots: labels.map((l, i) => ({ id: i, x: snap(xs[i] - cx), y: snap(ys[i] - cy) })),
    lines: [],
    next: labels.length,
  };
  for (const line of lines) {
    if (line.length < 2) continue; // a single dot needs no line
    const added = addLine(board, line.map((l) => id.get(l)));
    if (added.board) board = added.board;
  }
  return board;
}

/** The lines through every dot of `ids` (all of them, overlapping ones too). */
export function linesCovering(board, ids) {
  return board.lines.filter((line) => ids.every((id) => line.includes(id)));
}

/** Whether `id` is on no line. */
export const isLoose = (board, id) => !board.lines.some((line) => line.includes(id));

/**
 * Whether taking `take` is legal when the dots in `taken` are gone: a
 * nonempty set of distinct dots in play that lie together on one line. A dot
 * on no line forms a line on its own. (The engine checks the same with
 * board.isMove; test/play-model.test.mjs compares the two.)
 */
export function isMove(board, taken, take) {
  if (take.length === 0 || new Set(take).size !== take.length) return false;
  if (take.some((id) => taken.has(id) || !dot(board, id))) return false;
  return take.length === 1 || linesCovering(board, take).length > 0;
}

/** Dots in play, not in `selected`, that could join it: they share a line with all of it. */
export function additions(board, taken, selected) {
  const out = new Set();
  if (selected.length === 0) return out;
  for (const line of linesCovering(board, selected)) {
    for (const id of line) if (!taken.has(id) && !selected.includes(id)) out.add(id);
  }
  return out;
}

/** Whether `id` may join `selected` in a move. */
export function canAdd(board, taken, selected, id) {
  if (taken.has(id) || selected.includes(id) || !dot(board, id)) return false;
  return selected.length === 0 || additions(board, taken, selected).has(id);
}

/**
 * The position on the dots still in play, as the engine wants it: lines over
 * labels 0–127, where a dot's label is its index in board.dots. Loose dots
 * get a line of their own. `key` names the position (for caching answers).
 */
export function position(board, taken = new Set()) {
  const label = new Map(board.dots.map((d, i) => [d.id, i]));
  const lines = [];
  for (const line of board.lines) {
    const live = line.filter((id) => !taken.has(id)).map((id) => label.get(id));
    if (live.length > 0) lines.push(live);
  }
  for (const d of board.dots) {
    if (!taken.has(d.id) && isLoose(board, d.id)) lines.push([label.get(d.id)]);
  }
  const key = lines.map((l) => l.join('.')).sort().join('|');
  return { lines, key, ids: board.dots.map((d) => d.id), label };
}

/** The labels of `ids` in `pos`, sorted. */
export const toLabels = (pos, ids) => ids.map((id) => pos.label.get(id)).sort((a, b) => a - b);

/** The dot ids of engine labels in `pos`. */
export const toIds = (pos, labels) => Array.from(labels, (l) => pos.ids[l]);

/** The bounding box of the dots, or undefined for an empty board. */
export function bounds(board) {
  if (board.dots.length === 0) return undefined;
  const xs = board.dots.map((d) => d.x);
  const ys = board.dots.map((d) => d.y);
  return { x0: Math.min(...xs), y0: Math.min(...ys), x1: Math.max(...xs), y1: Math.max(...ys) };
}
