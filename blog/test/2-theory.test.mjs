// Section 2: the facts its text states, checked against the engine.

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { test } from 'node:test';
import { pathToFileURL } from 'node:url';

const pkg = process.env.BLOG_DIST
  ? pathToFileURL(resolve(process.env.BLOG_DIST, 'pkg') + '/')
  : new URL('../dist/pkg/', import.meta.url);
const nim = await import(new URL('nim_web.js', pkg));
nim.initSync({ module: readFileSync(new URL('nim_web_bg.wasm', pkg)) });
const { Board } = nim;

test('win and lose: dots, pairs, the 2×2 grid', () => {
  assert.equal(nim.nimber(Board.heaps([1])), 1);
  assert.ok(nim.isLosing(Board.heaps([1, 1])));
  assert.ok(!nim.isLosing(Board.heaps([1, 2])));
  assert.ok(nim.isLosing(Board.rect(2, 2)));
  // The corner of three dots in the 2×2 grid: taking the corner leaves a loss.
  const corner = Board.rect(2, 2).play([0]);
  assert.ok(nim.isLosing(corner.play([3])));
});

test('the table of pairs: losing exactly where the nimbers are equal', () => {
  const pieces = [
    Board.heaps([1]),
    Board.heaps([2]),
    Board.heaps([3]),
    Board.fromLines([[0, 1], [1, 2]]),
    Board.rect(2, 3),
  ];
  assert.deepEqual(pieces.map((p) => nim.nimber(p)), [1, 2, 3, 3, 1]);
  for (const a of pieces) {
    for (const b of pieces) {
      const lines = [];
      for (let i = 0; i < a.lineCount(); i++) lines.push(Array.from(a.line(i)));
      const shift = Math.max(...a.labels()) + 1;
      for (let i = 0; i < b.lineCount(); i++) lines.push(Array.from(b.line(i), (l) => l + shift));
      const sum = Board.fromLines(lines);
      assert.equal(nim.isLosing(sum), nim.nimber(a) === nim.nimber(b));
      assert.equal(nim.nimberByDefinition(sum), nim.nimber(a) ^ nim.nimber(b));
    }
  }
});

test('heaps have their size; the mex rule agrees with the solver', () => {
  for (let n = 0; n <= 8; n++) assert.equal(nim.nimberByDefinition(Board.heaps([n])), n);
  for (const board of [Board.rect(3, 3), Board.rect(3, 4), Board.triangle(3), Board.triangle(4)]) {
    assert.equal(nim.nimberByDefinition(board), nim.nimber(board));
  }
  assert.throws(() => nim.nimberByDefinition(Board.rect(4, 5)), /at most 16/);
});

test('the 2×3 grid is ∗1 and reaches ∗0, ∗3, ∗4, ∗5', () => {
  const analysis = nim.analyse(Board.rect(2, 3));
  assert.equal(analysis.nimber, 1);
  assert.deepEqual([...new Set(analysis.moves.map((m) => m.nimber))].sort(), [0, 3, 4, 5]);
});

test('Nim 3·4·5: XOR 2, taking two from the heap of 3 wins', () => {
  const board = Board.heaps([3, 4, 5]);
  assert.equal(nim.nimber(board), 2);
  assert.equal(nim.nimberByDefinition(board.play([1, 2])), 0);
});

test('the proof step on two heaps finds the move for every target', () => {
  for (let a = 1; a <= 7; a++) {
    for (let b = 1; b <= 7; b++) {
      for (let c = 0; c < (a ^ b); c++) {
        const d = c ^ a ^ b;
        const k = 31 - Math.clz32(d);
        const inA = (a >> k) & 1;
        const after = (inA ? a : b) ^ d;
        assert.ok(after < (inA ? a : b));
        const heaps = Board.heaps(inA ? [after, b] : [a, after]);
        assert.equal(nim.nimberByDefinition(heaps), c);
      }
    }
  }
});
