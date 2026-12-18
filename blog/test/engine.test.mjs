// Checks the WebAssembly engine under node: npm test (after sh build.sh).
// The nimbers are the native engine's (cargo test -p nim_web checks them too).

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';

const pkg = process.env.BLOG_DIST
  ? pathToFileURL(resolve(process.env.BLOG_DIST, 'pkg') + '/')
  : new URL('../dist/pkg/', import.meta.url);
const nim = await import(new URL('nim_web.js', pkg));
nim.initSync({ module: readFileSync(new URL('nim_web_bg.wasm', pkg)) });

test('nimbers agree with the native engine', () => {
  assert.equal(nim.nimber(nim.Board.rect(3, 3)), 0);
  assert.equal(nim.nimber(nim.Board.rect(4, 7)), 1);
  assert.equal(nim.nimber(nim.Board.triangle(5)), 9);
  assert.equal(nim.nimber(nim.Board.rect(3, 10)), 8);
  assert.equal(nim.nimber(nim.Board.heaps([3, 4, 5])), 3 ^ 4 ^ 5);
});

test('moves, analysis and parts', () => {
  const board = nim.Board.rect(3, 4);
  assert.ok(board.isMove([0, 1, 2]));
  assert.ok(!board.isMove([0, 4]));
  assert.throws(() => board.play([0, 4]), /not a move/);
  const analysis = nim.analyse(board);
  assert.equal(analysis.nimber, nim.nimber(board));
  for (const move of analysis.moves) {
    assert.equal(move.nimber, nim.nimber(board.play(move.take)));
  }
  assert.deepEqual(Array.from(nim.winningMove(board)), Array.from(analysis.moves[0].take));
  const parts = nim.parts(nim.Board.kayles(5).play([2]));
  assert.deepEqual(parts.map((p) => [Array.from(p.nodes), p.nimber]), [[[0, 1], 2], [[3, 4], 2]]);
});

test('custom boards and a full game', () => {
  let board = nim.Board.fromLines([[0, 1, 2], [2, 3], [3, 4, 0]]);
  assert.equal(board.layout().length, 10);
  let moves = 0;
  for (let take; (take = nim.botMove(board)); moves++) board = board.play(take);
  assert.ok(board.isOver() && moves > 0);
  assert.equal(nim.botMove(board), undefined);
});

test('deep searches fit in the stack', () => {
  // The search goes about one level per node: 127 nodes is the deepest board.
  assert.equal(nim.nimber(nim.Board.kayles(127)), 2);
});
