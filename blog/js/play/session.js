// Everything the page knows apart from the screen: the board and its edit
// history, the game on it, the selection, and what the reader asked the
// solver to show. Commands follow NIM Studio (crates/nim_studio/src/studio.rs).
// No DOM; runs under node (test/play-session.test.mjs).

import * as M from './model.js';
import * as G from './game.js';

const HISTORY_LIMIT = 200;
const NONE_TAKEN = new Set(); // shared, never changed

export class Session {
  constructor(board = M.emptyBoard()) {
    this.mode = 'draw'; // 'draw' | 'play'
    this.board = board;
    this.undoStack = [];
    this.redoStack = [];
    this.game = G.newGame();
    this.gameTopology = M.topologyKey(board);
    this.selection = { dots: [], line: null };
    this.opponent = 'human'; // 'human' | 'bot'
    this.botSide = 1; // the player the bot is: 0 moves first, 1 second
    this.analysis = false;
    this.revealKey = null; // the position whose nimber was asked for
    this.hintKey = null; // the position whose winning move was asked for
    this.notice = null; // { text, error, flash: [ids], serial }
    this.serial = 0;
    this.fitRequested = true;
  }

  // ---- reading ----

  /** The dots taken in the game (none while drawing). */
  get taken() {
    if (this.mode !== 'play') return NONE_TAKEN;
    if (this._takenFor !== this.game.history) {
      this._takenFor = this.game.history;
      this._taken = G.takenDots(this.game);
    }
    return this._taken;
  }

  /** The position on the dots in play, as the engine wants it (see model.position). */
  position() {
    const taken = this.taken;
    if (this._posBoard !== this.board || this._posTaken !== taken) {
      this._posBoard = this.board;
      this._posTaken = taken;
      this._pos = M.position(this.board, taken);
    }
    return this._pos;
  }

  /** The position left by taking the selection, if it is a legal move in a game. */
  afterSelection() {
    if (this.mode !== 'play' || !this.isMove(this.selection.dots)) return undefined;
    return M.position(this.board, new Set([...this.taken, ...this.selection.dots]));
  }

  isLive(id) {
    return !!M.dot(this.board, id) && !this.taken.has(id);
  }

  isMove(take) {
    return M.isMove(this.board, this.taken, take);
  }

  /** Dots that can still join the selection in a game. */
  additions() {
    if (this.mode !== 'play') return new Set();
    return M.additions(this.board, this.taken, this.selection.dots);
  }

  get dotCount() {
    return this.board.dots.length;
  }

  winner() {
    return this.mode === 'play' ? G.winner(this.board, this.game) : undefined;
  }

  toMove() {
    return G.toMove(this.game);
  }

  isBot(player) {
    return this.opponent === 'bot' && player === this.botSide;
  }

  /** Whether the bot is to move in an unfinished game. */
  isBotTurn() {
    return this.mode === 'play' && this.dotCount > 0 && this.isBot(this.toMove()) && this.winner() === undefined;
  }

  /** Whether the reader may pick dots: always while drawing, on their own turn in a game. */
  canSelect() {
    return this.mode === 'draw' || (!this.isBotTurn() && this.winner() === undefined && this.dotCount > 0);
  }

  playerName(player) {
    if (this.opponent === 'bot') return this.isBot(player) ? 'The bot' : 'You';
    return `Player ${player + 1}`;
  }

  /** Whose turn it is, or who won, in words. */
  statusText() {
    if (this.mode !== 'play') return '';
    if (this.dotCount === 0) return 'The board is empty. Draw some dots first.';
    const won = this.winner();
    if (won !== undefined) {
      const name = this.playerName(won);
      return name === 'You' ? 'You took the last dot and win.' : `${name} took the last dot and wins.`;
    }
    if (this.isBotTurn()) return 'The bot is thinking about its move.';
    const name = this.playerName(this.toMove());
    return name === 'You' ? 'Your move.' : `${name} to move.`;
  }

  /** Whether the nimber of the current position is to be shown. */
  showsNimber() {
    return this.analysis || this.revealKey === this.position().key;
  }

  isHinting() {
    return this.mode === 'play' && this.hintKey === this.position().key;
  }

  // ---- notices ----

  info(text) {
    this.notice = { text, error: false, flash: [], serial: ++this.serial };
  }

  error(text, flash = []) {
    this.notice = { text, error: true, flash, serial: ++this.serial };
  }

  // ---- shared commands ----

  setMode(mode) {
    if (this.mode === mode) return;
    this.mode = mode;
    this.selection = { dots: [], line: null };
    this.hintKey = null;
    // Resume the game unless the board changed or the game is over.
    if (mode === 'play' && (this.gameTopology !== M.topologyKey(this.board) || G.winner(this.board, this.game) !== undefined)) {
      this.newGame();
    }
  }

  clearSelection() {
    this.selection = { dots: [], line: null };
  }

  canUndo() {
    return this.mode === 'draw' ? this.undoStack.length > 0 : G.canUndo(this.game);
  }

  canRedo() {
    return this.mode === 'draw' ? this.redoStack.length > 0 : G.canRedo(this.game);
  }

  undo() {
    this.#step(true);
  }

  redo() {
    this.#step(false);
  }

  #step(back) {
    if (this.mode === 'draw') {
      const [from, to] = back ? [this.undoStack, this.redoStack] : [this.redoStack, this.undoStack];
      if (from.length === 0) return this.info(back ? 'There is nothing to undo.' : 'There is nothing to redo.');
      to.push(this.board);
      this.board = from.pop();
      this.clearSelection();
      return;
    }
    const step = back ? G.undo : G.redo;
    const before = this.game;
    this.game = step(this.game);
    if (this.game === before) return this.info(back ? 'There is nothing to undo.' : 'There is nothing to redo.');
    // Against the bot, carry on to the reader's next turn.
    while (this.opponent === 'bot' && this.isBot(this.toMove()) && this.winner() === undefined) {
      const next = step(this.game);
      if (next === this.game) break;
      this.game = next;
    }
    this.clearSelection();
  }

  /** Shows the nimber of the current position, or hides it again. */
  toggleReveal() {
    const key = this.position().key;
    this.revealKey = this.revealKey === key ? null : key;
  }

  toggleAnalysis() {
    this.analysis = !this.analysis;
  }

  /** Shows a winning move for the current position, or hides it. */
  toggleHint() {
    if (this.mode !== 'play' || !this.canSelect()) return;
    const key = this.position().key;
    this.hintKey = this.hintKey === key ? null : key;
  }

  // ---- drawing ----

  #checkpoint() {
    if (this.undoStack.length === HISTORY_LIMIT) this.undoStack.shift();
    this.undoStack.push(this.board);
    this.redoStack = [];
  }

  /** Replaces the board (a preset, a link, Clear), keeping the old one for undo. */
  replaceBoard(board) {
    this.setMode('draw');
    this.#checkpoint();
    this.board = board;
    this.clearSelection();
    this.fitRequested = true;
  }

  addDot(x, y, select = false) {
    const added = M.addDot(this.board, x, y);
    if (added.error) return this.error(added.error);
    this.#checkpoint();
    this.board = added.board;
    if (select) this.selection.dots = [...this.selection.dots, added.id];
    return added.id;
  }

  toggleDot(id) {
    const dots = this.selection.dots;
    this.selection = { ...this.selection, dots: dots.includes(id) ? dots.filter((d) => d !== id) : [...dots, id] };
  }

  toggleLine(index) {
    this.selection = { ...this.selection, line: this.selection.line === index ? null : index };
  }

  selectDots(ids) {
    this.selection = { ...this.selection, dots: [...ids] };
  }

  selectAll() {
    const live = this.board.dots.map((d) => d.id).filter((id) => this.isLive(id));
    if (this.mode === 'draw') this.selection = { dots: live, line: null };
    else if (this.canSelect() && this.isMove(live)) this.selection = { dots: live, line: null };
    else this.info('The dots left do not lie on one line, so they cannot all be taken at once.');
  }

  /** Makes a line through `ids` and selects it. */
  makeLine(ids) {
    const added = M.addLine(this.board, ids);
    if (added.error) {
      this.error(added.error, ids);
      return false;
    }
    this.#checkpoint();
    this.board = added.board;
    this.selection = { dots: [], line: added.index };
    return true;
  }

  makeLineFromSelection() {
    if (this.selection.dots.length < 2) return this.info('Pick at least two dots, then make a line through them.');
    return this.makeLine(this.selection.dots);
  }

  deleteSelection() {
    const { dots, line } = this.selection;
    if (dots.length === 0 && line === null) return this.info('Pick dots or a line to delete.');
    this.#checkpoint();
    // The line first: removing dots renumbers lines.
    if (line !== null) this.board = M.removeLine(this.board, line);
    this.board = M.removeDots(this.board, dots);
    this.clearSelection();
  }

  deleteDot(id) {
    if (!M.dot(this.board, id)) return;
    this.#checkpoint();
    this.board = M.removeDots(this.board, [id]);
    this.selection = { dots: this.selection.dots.filter((d) => d !== id), line: null };
  }

  deleteLine(index) {
    if (index >= this.board.lines.length) return;
    this.#checkpoint();
    this.board = M.removeLine(this.board, index);
    const line = this.selection.line;
    this.selection = { ...this.selection, line: line === index ? null : line !== null && line > index ? line - 1 : line };
  }

  /** Starts dragging dots: one undo step for the whole drag. */
  beginMove() {
    this.#checkpoint();
    this.moving = this.board;
  }

  moveDots(moves) {
    this.board = M.moveDots(this.board, moves);
  }

  /** Ends a drag; a drag that moved nothing leaves no undo step. */
  endMove() {
    if (this.moving && this.moving.dots.every((d, i) => d === this.board.dots[i])) this.undoStack.pop();
    this.moving = undefined;
  }

  /** Puts the dots of an abandoned drag back. */
  cancelMove() {
    if (this.moving) this.board = this.undoStack.pop() ?? this.board;
    this.moving = undefined;
  }

  clearBoard() {
    if (this.dotCount > 0) this.replaceBoard(M.emptyBoard());
  }

  // ---- playing ----

  /** Picks or unpicks a dot, as in the article: a dot that does not fit starts a new pick. */
  clickDot(id) {
    if (!this.canSelect() || !this.isLive(id)) return;
    const dots = this.selection.dots;
    if (dots.includes(id)) this.selection = { dots: dots.filter((d) => d !== id), line: null };
    else if (M.canAdd(this.board, this.taken, dots, id)) this.selection = { dots: [...dots, id], line: null };
    else this.selection = { dots: [id], line: null };
  }

  /** Adds a dot crossed by a dragging pick, if it fits. */
  sweepDot(id) {
    if (this.canSelect() && M.canAdd(this.board, this.taken, this.selection.dots, id)) {
      this.selection = { dots: [...this.selection.dots, id], line: null };
    }
  }

  /** Picks the dots of a line that are still in play. */
  selectLineDots(index) {
    if (!this.canSelect()) return;
    const line = this.board.lines[index];
    if (line) this.selection = { dots: line.filter((id) => this.isLive(id)), line: null };
  }

  /** Picks a move, if it is legal. */
  selectMove(ids) {
    if (this.canSelect() && this.isMove(ids)) this.selection = { dots: [...ids], line: null };
  }

  /** Takes the picked dots. */
  take() {
    if (this.mode !== 'play') return false;
    if (this.winner() !== undefined) return this.info('The game is over. Restart to play again.'), false;
    if (this.isBotTurn()) return this.info('Wait for the bot to move.'), false;
    return this.#play(this.selection.dots);
  }

  /** Plays the bot's move. */
  playBot(take) {
    return this.isBotTurn() && this.#play(take);
  }

  #play(take) {
    const result = G.play(this.board, this.game, take);
    if (result.error) {
      this.error(result.error, take);
      return false;
    }
    this.game = result.game;
    this.clearSelection();
    return true;
  }

  newGame() {
    this.game = G.newGame();
    this.gameTopology = M.topologyKey(this.board);
    this.clearSelection();
  }

  /** The last move and who made it, for marking on the board. */
  lastMove() {
    if (this.mode !== 'play' || this.game.history.length === 0) return undefined;
    return { dots: this.game.history[this.game.history.length - 1], player: G.lastMover(this.game) };
  }

  /** The smallest move: the first dot in play. The bot plays it when told to hurry. */
  smallestMove() {
    const first = this.board.dots.find((d) => this.isLive(d.id));
    return first ? [first.id] : undefined;
  }
}

/**
 * Of several winning moves (dot ids, already aligned with the selection by
 * the engine), the one that keeps the whole selection, else the one that
 * keeps most of it. Returns { dots, extends } or undefined.
 */
export function bestHint(moves, selected) {
  if (moves.length === 0) return undefined;
  const keeps = (move) => selected.filter((id) => move.includes(id)).length;
  const full = moves.find((move) => keeps(move) === selected.length);
  const best = full ?? moves.reduce((a, b) => (keeps(b) > keeps(a) ? b : a));
  return { dots: best, extends: keeps(best) === selected.length };
}
