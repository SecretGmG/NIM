// The moves played on a board, with undo and redo. A value: every change
// returns a new game. No DOM; runs under node.
//
//   game = { history: [[id, …], …], future: [[id, …], …] }
//
// Players are 0 (moves first) and 1. Whoever takes the last dot wins.

import { isMove } from './model.js';

export const newGame = () => ({ history: [], future: [] });

/** The dots taken so far. */
export function takenDots(game) {
  return new Set(game.history.flat());
}

/** The player to move: 0 or 1. */
export const toMove = (game) => game.history.length % 2;

/** The player who made the last move, or undefined before the first. */
export const lastMover = (game) => (game.history.length ? (game.history.length - 1) % 2 : undefined);

/** The winner once every dot of `board` is taken, else undefined. */
export function winner(board, game) {
  if (board.dots.length === 0 || game.history.length === 0) return undefined;
  return takenDots(game).size === board.dots.length ? lastMover(game) : undefined;
}

/** Plays `take`; returns { game } or { error } saying why it is not a move. */
export function play(board, game, take) {
  if (winner(board, game) !== undefined) return { error: 'The game is over.' };
  if (take.length === 0) return { error: 'Pick some dots first.' };
  if (!isMove(board, takenDots(game), take)) {
    return { error: 'Those dots do not lie together on one line, so they cannot be taken in one move.' };
  }
  const sorted = [...take].sort((a, b) => a - b);
  return { game: { history: [...game.history, sorted], future: [] } };
}

export const canUndo = (game) => game.history.length > 0;
export const canRedo = (game) => game.future.length > 0;

export function undo(game) {
  if (!canUndo(game)) return game;
  return { history: game.history.slice(0, -1), future: [game.history[game.history.length - 1], ...game.future] };
}

export function redo(game) {
  if (!canRedo(game)) return game;
  return { history: [...game.history, game.future[0]], future: game.future.slice(1) };
}
