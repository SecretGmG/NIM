// Checks the play page's plain modules (js/play/*) under node, and that they
// agree with the engine: npm test (after sh build.sh).

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { test } from 'node:test';
import { pathToFileURL } from 'node:url';

import { decodeBoard, encodeBoard } from '../js/play/codec.js';
import * as G from '../js/play/game.js';
import * as M from '../js/play/model.js';
import { Session, bestHint } from '../js/play/session.js';
import { lineShape, shapeDistance } from '../js/play/shape.js';

const pkg = process.env.BLOG_DIST
  ? pathToFileURL(resolve(process.env.BLOG_DIST, 'pkg') + '/')
  : new URL('../dist/pkg/', import.meta.url);
const nim = await import(new URL('nim_web.js', pkg));
nim.initSync({ module: readFileSync(new URL('nim_web_bg.wasm', pkg)) });

/** As boardData in js/lib/engine.js (which imports the engine from the page's own folder). */
function boardData(board) {
  const lines = [];
  for (let i = 0; i < board.lineCount(); i++) lines.push(Array.from(board.line(i)));
  return { labels: Array.from(board.labels()), lines, xy: Array.from(board.layout()) };
}

/** A board of `n` dots in a row and the given lines (by index). */
function drawn(n, lines) {
  let board = M.emptyBoard();
  for (let i = 0; i < n; i++) board = M.addDot(board, i, (i * 7) % 3).board;
  for (const line of lines) board = M.addLine(board, line).board ?? board; // duplicates are skipped
  return board;
}

const engineBoard = (board, taken = new Set()) => nim.Board.fromLines(M.position(board, taken).lines);
const rect = (rows, cols) => M.fromEngineData(boardData(nim.Board.rect(rows, cols)));

// A small deterministic random generator, so failures repeat.
function random(seed) {
  return () => {
    seed = (seed * 1103515245 + 12345) % 2147483648;
    return seed / 2147483648;
  };
}

test('editing: lines, deleting dots, the dot limit', () => {
  let board = drawn(5, [[0, 1, 2], [2, 3]]);
  assert.deepEqual(board.lines, [[0, 1, 2], [2, 3]]);
  assert.match(M.addLine(board, [2, 3]).error, /already a line/);
  assert.match(M.addLine(board, [4]).error, /at least two/);
  // Deleting a dot shrinks its lines; a line left with one dot goes.
  board = M.removeDots(board, [3]);
  assert.deepEqual(board.lines, [[0, 1, 2]]);
  board = M.removeDots(board, [0, 1]);
  assert.deepEqual(board.lines, []);
  assert.equal(board.dots.length, 2);
  // At most 128 dots.
  let full = M.emptyBoard();
  for (let i = 0; i < M.MAX_DOTS; i++) full = M.addDot(full, i, 0).board;
  const refused = M.addDot(full, 0, 1);
  assert.equal(refused.board, undefined);
  assert.match(refused.error, /at most 128 dots/);
});

test('legal moves agree with the engine, loose dots included', () => {
  const next = random(7);
  for (let round = 0; round < 60; round++) {
    const n = 3 + Math.floor(next() * 7);
    const lines = [];
    for (let l = 0; l < 1 + next() * 4; l++) {
      const line = [...Array(n).keys()].filter(() => next() < 0.45);
      if (line.length >= 2) lines.push(line);
    }
    const board = drawn(n, lines);
    const taken = new Set([...Array(n).keys()].filter(() => next() < 0.25));
    const live = [...Array(n).keys()].filter((id) => !taken.has(id));
    if (live.length === 0) continue;
    const engine = engineBoard(board, taken);
    const pos = M.position(board, taken);
    // Every subset of up to 3 live dots.
    for (const a of live) {
      for (const b of live) {
        for (const c of live) {
          const take = [...new Set([a, b, c])];
          assert.equal(M.isMove(board, taken, take), engine.isMove(M.toLabels(pos, take)), `${JSON.stringify(board.lines)} taken ${[...taken]} take ${take}`);
        }
      }
    }
    // A loose dot can be taken on its own.
    for (const id of live) assert.ok(M.isMove(board, taken, [id]));
  }
});

test('positions: nimbers of drawn boards match the engine presets', () => {
  // A 3×4 rectangle rebuilt from the engine's preset has the same nimber.
  const board = rect(3, 4);
  assert.equal(board.dots.length, 12);
  assert.equal(board.lines.length, 7);
  assert.equal(nim.nimber(engineBoard(board)), nim.nimber(nim.Board.rect(3, 4)));
  // Three loose dots are three heaps of one: ∗1 ⊕ ∗1 ⊕ ∗1 = ∗1.
  assert.equal(nim.nimber(engineBoard(drawn(3, []))), 1);
  // Kayles of 5 with the middle taken: two equal pieces, nimber 0.
  const kayles = M.fromEngineData(boardData(nim.Board.kayles(5)));
  const taken = new Set([2]);
  const parts = nim.parts(engineBoard(kayles, taken));
  assert.equal(parts.length, 2);
  assert.equal(parts[0].nimber ^ parts[1].nimber, 0);
});

test('the address encoding round-trips and stays short', () => {
  for (const board of [M.emptyBoard(), drawn(6, [[0, 1, 2], [2, 3, 5], [1, 4]]), rect(10, 10)]) {
    const code = encodeBoard(board);
    assert.match(code, /^1\.[A-Za-z0-9_-]*$/);
    const back = decodeBoard(code);
    assert.deepEqual(back.dots.map((d) => [d.x, d.y]), board.dots.map((d) => [d.x, d.y]));
    const index = new Map(board.dots.map((d, i) => [d.id, i]));
    assert.deepEqual(back.lines, board.lines.map((l) => l.map((id) => index.get(id))));
  }
  // Negative and fractional positions.
  let board = M.emptyBoard();
  board = M.addDot(board, -3.14, 2.71).board;
  board = M.addDot(board, 100.05, -0.1).board;
  const back = decodeBoard(encodeBoard(board));
  assert.deepEqual(back.dots.map((d) => [d.x, d.y]), [[-3.1, 2.7], [100.1, -0.1]]);
  assert.ok(encodeBoard(rect(10, 10)).length < 600);
  assert.throws(() => decodeBoard('9.AAAA'), /format/);
  assert.throws(() => decodeBoard('1.%%%'), /damaged/);
  assert.throws(() => decodeBoard('1.Bw'), /damaged/);
});

test('games: turns, the winner, undo and redo', () => {
  const board = drawn(3, [[0, 1]]);
  let game = G.newGame();
  assert.match(G.play(board, game, [0, 2]).error, /one line/);
  game = G.play(board, game, [0, 1]).game;
  assert.equal(G.toMove(game), 1);
  assert.equal(G.winner(board, game), undefined);
  game = G.play(board, game, [2]).game;
  assert.equal(G.winner(board, game), 1);
  assert.match(G.play(board, game, [2]).error, /over/);
  game = G.undo(game);
  assert.equal(G.winner(board, game), undefined);
  game = G.redo(game);
  assert.equal(G.winner(board, game), 1);
});

test('session: the game resumes only on an unchanged board', () => {
  const s = new Session(drawn(4, [[0, 1, 2, 3]]));
  s.setMode('play');
  s.selection.dots = [0, 1];
  assert.ok(s.take());
  s.setMode('draw');
  // Moving dots keeps the game.
  s.beginMove();
  s.moveDots(new Map([[0, [5, 5]]]));
  s.endMove();
  s.setMode('play');
  assert.equal(s.game.history.length, 1);
  // Adding a dot starts afresh.
  s.setMode('draw');
  s.addDot(9, 9);
  s.setMode('play');
  assert.equal(s.game.history.length, 0);
});

test('session: against the bot, undo returns to your own turn', () => {
  const s = new Session(drawn(6, [[0, 1, 2, 3, 4, 5]]));
  s.opponent = 'bot';
  s.botSide = 1;
  s.setMode('play');
  s.selection.dots = [0];
  s.take();
  assert.ok(s.isBotTurn());
  assert.ok(!s.canSelect());
  assert.ok(s.playBot([1, 2]));
  assert.equal(s.toMove(), 0);
  s.undo();
  assert.equal(s.game.history.length, 0, 'undo skips the bot move and the reader’s');
  s.redo();
  assert.equal(s.game.history.length, 2);
  // The bot moving first: undo stops on the reader's turn, after the bot's first move.
  s.botSide = 0;
  s.newGame();
  assert.ok(s.isBotTurn());
  s.playBot([0]);
  s.selection.dots = [1];
  s.take();
  s.playBot([2]);
  s.undo();
  assert.equal(s.game.history.length, 1);
  assert.ok(!s.isBotTurn());
});

test('session: picking follows the article, illegal takes are refused', () => {
  const s = new Session(drawn(5, [[0, 1, 2], [2, 3]]));
  s.setMode('play');
  s.clickDot(0);
  s.clickDot(1);
  assert.deepEqual(s.selection.dots, [0, 1]);
  assert.deepEqual([...s.additions()], [2]);
  // A dot that does not fit starts a new pick.
  s.clickDot(3);
  assert.deepEqual(s.selection.dots, [3]);
  s.selectLineDots(0);
  assert.deepEqual(s.selection.dots, [0, 1, 2]);
  s.selection.dots = [0, 3];
  assert.equal(s.take(), false);
  assert.ok(s.notice.error);
  assert.deepEqual(s.notice.flash, [0, 3]);
  // The loose dot 4 alone is a move.
  s.selection.dots = [4];
  assert.ok(s.take());
});

test('session: drawing commands and undo', () => {
  const s = new Session();
  const a = s.addDot(0, 0);
  const b = s.addDot(1, 0);
  const c = s.addDot(2, 1);
  assert.ok(s.makeLine([a, b, c]));
  assert.equal(s.selection.line, 0);
  s.deleteSelection();
  assert.equal(s.board.lines.length, 0);
  s.undo();
  assert.equal(s.board.lines.length, 1);
  s.redo();
  assert.equal(s.board.lines.length, 0);
  s.undo();
  s.deleteDot(b);
  assert.deepEqual(s.board.lines, [[a, c]]);
  s.undo();
  s.undo();
  assert.equal(s.board.lines.length, 0);
  assert.equal(s.dotCount, 3);
  // A drag that moves nothing leaves no undo step.
  const steps = s.undoStack.length;
  s.beginMove();
  s.endMove();
  assert.equal(s.undoStack.length, steps);
});

test('reveal and hint hide themselves when the position changes', () => {
  const s = new Session(drawn(3, [[0, 1, 2]]));
  s.setMode('play');
  s.toggleReveal();
  assert.ok(s.showsNimber());
  s.toggleHint();
  assert.ok(s.isHinting());
  s.selection.dots = [0];
  s.take();
  assert.ok(!s.showsNimber());
  assert.ok(!s.isHinting());
});

test('winning moves, hints and the bot agree with the analysis', () => {
  for (const make of [() => nim.Board.rect(3, 4), () => nim.Board.triangle(4), () => nim.Board.heaps([1, 2, 4]), () => nim.Board.rect(3, 3)]) {
    const board = M.fromEngineData(boardData(make()));
    const engine = engineBoard(board);
    const analysis = nim.analyse(engine);
    const zeros = analysis.moves.filter((m) => m.nimber === 0).map((m) => Array.from(m.take).join(','));
    const winning = nim.winningMoves(engine).map((m) => Array.from(m.take).join(','));
    assert.deepEqual([...winning].sort(), [...zeros].sort());
    for (const take of nim.winningMoves(engine)) {
      // Aligned with any preference, a winning move stays winning.
      const aligned = Array.from(nim.alignMove(engine, take.take, [0]));
      assert.ok(nim.isLosing(engine.play(aligned)));
    }
  }
  // bestHint keeps the whole selection when it can.
  assert.deepEqual(bestHint([[1, 2], [3, 4]], [3]), { dots: [3, 4], extends: true });
  assert.deepEqual(bestHint([[1, 2], [3, 4]], [3, 9]), { dots: [3, 4], extends: false });
  assert.equal(bestHint([], [1]), undefined);
});

test('a two-player game on a drawn board plays to the end', () => {
  const s = new Session(rect(3, 3));
  s.setMode('play');
  let moves = 0;
  while (s.winner() === undefined) {
    const pos = s.position();
    const take = M.toIds(pos, nim.botMove(nim.Board.fromLines(pos.lines)));
    s.selection.dots = take;
    assert.ok(s.take(), `move ${take}`);
    moves += 1;
  }
  // 3×3 has nimber 0: with best play the second player wins.
  assert.equal(s.winner(), 1);
  assert.match(s.statusText(), /Player 2 took the last dot/);
  assert.ok(moves >= 2);
});

test('line shapes: a row is a stroke, a spread is a closed loop', () => {
  assert.equal(lineShape([[0, 0], [2, 0.1], [1, 0]]).kind, 'path');
  const hull = lineShape([[0, 0], [2, 0], [1, 2], [1, 0.5]]);
  assert.equal(hull.kind, 'hull');
  assert.equal(hull.points.length, 3);
  assert.equal(shapeDistance(hull, [1, 0.5]), 0);
  assert.ok(shapeDistance(hull, [5, 5]) > 3);
});
