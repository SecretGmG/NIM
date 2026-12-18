// The solver for the play page, in a Web Worker so that a long search never
// freezes the page. It loads the same engine as the article and keeps its
// cache for as long as the page keeps this worker (see solver.js).
//
// Message in:  { id, kind, lines, prefer?, candidates? }
// Message out: { id, value, ms } or { id, error, ms }

import init, * as nim from '../../pkg/nim_web.js';

const ready = init();
const labels = (array) => Array.from(array ?? []);

const QUESTIONS = {
  nimber: (board) => nim.nimber(board),
  /** The independent pieces with their nimbers; they XOR to the board's. */
  parts: (board) => nim.parts(board).map((p) => ({ nodes: labels(p.nodes), nimber: p.nimber })),
  /** Every winning move, one per class of interchangeable moves. */
  winning: (board) => nim.winningMoves(board).map((m) => labels(m.take)),
  /** The bot's move: a winning move, else the smallest. */
  bot: (board) => labels(nim.botMove(board)),
  /**
   * Winning moves aligned with the dots already picked: the given
   * candidates, or one the solver finds. Empty when every move loses.
   */
  hint: (board, { prefer = [], candidates }) => {
    const moves = candidates ?? [nim.winningMove(board)].filter(Boolean).map(labels);
    return moves.map((take) => labels(nim.alignMove(board, take, prefer)));
  },
};

self.onmessage = async ({ data }) => {
  await ready;
  const started = performance.now();
  const { id, kind, lines } = data;
  try {
    const board = nim.Board.fromLines(lines);
    const value = QUESTIONS[kind](board, data);
    board.free();
    self.postMessage({ id, value, ms: performance.now() - started });
  } catch (error) {
    self.postMessage({ id, error: String(error?.message ?? error), ms: performance.now() - started });
  }
};
