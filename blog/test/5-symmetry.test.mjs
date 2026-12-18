// Section 5: the facts the text states, checked on the WebAssembly engine.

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

test('copycat boards have pairings that the bot can always copy', () => {
  for (const make of [() => nim.Board.heaps([3, 3]), () => nim.Board.rect(2, 4), () => nim.Board.rect(4, 4)]) {
    let board = make();
    const search = nim.findMirror(board);
    assert.ok(search.found);
    const partner = new Map();
    for (let i = 0; i < search.pairs.length; i += 2) {
      partner.set(search.pairs[i], search.pairs[i + 1]);
      partner.set(search.pairs[i + 1], search.pairs[i]);
    }
    // Play out a game: the first player takes the first move offered, the
    // copycat its mirror image. The copycat takes the last dot.
    let last;
    while (!board.isOver()) {
      const move = Array.from(board.moves()[0].take);
      board = board.play(move);
      const copy = move.map((l) => partner.get(l));
      assert.ok(board.isMove(copy));
      board = board.play(copy);
      last = 'copycat';
    }
    assert.equal(last, 'copycat');
  }
});

test('the 4×7 and 8×8 grids, as the text tells it', () => {
  nim.clearCache();
  assert.equal(nim.isLosing(nim.Board.rect(4, 7)), false);
  let stats = nim.cacheStats();
  assert.equal(stats.searched, 1);
  assert.equal(stats.symmetric, 1);
  assert.deepEqual(Array.from(nim.winningMove(nim.Board.rect(4, 7))), [0, 1, 2, 3]); // a column
  assert.ok(nim.findMirror(nim.Board.rect(4, 6)).found);

  nim.clearCache();
  assert.equal(nim.nimber(nim.Board.rect(4, 7)), 1);
  assert.equal(nim.cacheStats().searched, 12319);

  nim.clearCache();
  assert.equal(nim.nimber(nim.Board.rect(8, 8)), 0);
  stats = nim.cacheStats();
  assert.equal(stats.searched, 1);
  assert.equal(stats.symmetric, 1);
});

test('one-way street: nimber 0 without a pairing', () => {
  assert.equal(nim.nimber(nim.Board.rect(3, 3)), 0);
  assert.equal(nim.findMirror(nim.Board.rect(3, 3)).reason, 'odd-dots');
  const stairs = nim.Board.fromLines([[0, 1, 2], [3, 4], [1, 3], [2, 4, 5]]);
  assert.equal(nim.nimber(stairs), 0);
  assert.equal(nim.findMirror(stairs).reason, 'odd-class-colour');
});
