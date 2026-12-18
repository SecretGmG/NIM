// Checks the numbers section 3 states in its text, and its bindings, under
// node: BLOG_DIST=<dist> npm test (after sh build.sh).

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

test('the definition: plays and positions in the text', () => {
  const small = nim.naiveWork(nim.Board.rect(3, 3));
  assert.equal(small.plays, 4098154);
  assert.equal(small.positions, 512);
  const big = nim.naiveWork(nim.Board.rect(4, 4));
  assert.equal(big.plays, 589377642014353);
  assert.equal(big.positions, 65536);
});

test('pieces, values and questions agree on the nimber', () => {
  for (const board of [nim.Board.rect(2, 3), nim.Board.rect(3, 3), nim.Board.triangle(4), nim.Board.rect(3, 4), nim.Board.rect(4, 4)]) {
    const n = nim.nimber(board);
    assert.equal(nim.valuesWork(board).nimber, n);
    assert.equal(nim.solverWork(board, false).nimber, n);
    assert.equal(nim.solverWork(board, true).nimber === 0, n === 0);
    // Questions list fewer pieces than computing every value.
    assert.ok(nim.solverWork(board, false).expanded < nim.valuesWork(board).expanded);
  }
});

test('mirror grids need no listed moves', () => {
  for (const [r, c] of [[2, 2], [2, 4], [4, 4]]) {
    const work = nim.solverWork(nim.Board.rect(r, c), false);
    assert.equal(work.expanded, 0);
    assert.equal(work.symmetric, 1);
    assert.equal(work.nimber, 0);
  }
});

test('the bound pieces: every value below the dot count is reached', () => {
  for (const [board, nodes] of [[nim.Board.rect(3, 3), [5, 6, 7, 8]], [nim.Board.rect(3, 4), [1, 5, 8, 9, 10, 11]]]) {
    const piece = nim.keepOnly(board, nodes);
    assert.equal(nim.parts(piece).length, 1);
    const analysis = nim.analyse(piece);
    assert.equal(analysis.nimber, nodes.length);
    const reached = new Set(analysis.moves.map((m) => m.nimber));
    for (let v = 0; v < nodes.length; v++) assert.ok(reached.has(v), `${v}`);
  }
});

test('the bound pieces were settled by the bound in the search', () => {
  for (const [board, nodes] of [[nim.Board.rect(3, 3), [5, 6, 7, 8]], [nim.Board.rect(3, 4), [1, 5, 8, 9, 10, 11]]]) {
    const trace = nim.trace(board, false);
    // Some question about a piece of that shape and value ended with a no
    // that left the bound as the only candidate.
    const settled = trace.nodes.some((n) => n.kind === 'question' && n.candidate && n.nimber === nodes.length
      && n.nodes.length === nodes.length
      && nim.nimber(nim.keepOnly(board, Array.from(n.nodes))) === nodes.length);
    assert.ok(settled);
    trace.free();
  }
});

test('the figure\'s searches are short and agree with the solver', () => {
  for (const board of [nim.Board.rect(2, 3), nim.Board.triangle(3), nim.Board.rect(3, 3)]) {
    for (const zero of [false, true]) {
      const trace = nim.trace(board, zero);
      const work = nim.solverWork(board, zero);
      assert.ok(trace.questions <= 40, `${trace.questions} questions`);
      assert.equal(trace.nimber, work.nimber);
      assert.equal(trace.searched, work.searched);
      assert.equal(trace.expanded, work.expanded);
      assert.equal(trace.nimber === 0, nim.nimber(board) === 0);
      if (!zero) assert.equal(trace.nimber, nim.nimber(board));
      trace.free();
    }
  }
});

test('the 3×3 grid shows the early stops the text names', () => {
  const trace = nim.trace(nim.Board.rect(3, 3), false);
  const nodes = trace.nodes;
  // A question answered from the cache, the bound leaving one candidate, a
  // move that leaves a mirrored piece, and a witness.
  assert.ok(nodes.some((n) => n.kind === 'question' && (n.how === 'cache' || n.how === 'excluded')));
  assert.ok(nodes.some((n) => n.kind === 'question' && n.candidate));
  assert.ok(nodes.some((n) => n.kind === 'move' && n.how === 'mirror'));
  assert.ok(nodes.some((n) => n.kind === 'question' && n.how === 'witness'));
  trace.free();
});
