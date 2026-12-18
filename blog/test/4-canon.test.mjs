// Section 4: the normal forms and the steps the figures show, under node.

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

/** Board A of the section: a triangle of side 4 without dots 0 and 6. */
function boardA() {
  const board = nim.Board.triangle(4).play([0]).play([6]);
  return nim.Board.fromLines(JSON.parse(String(board)), board.layout());
}

test('renaming the dots keeps the normal form', () => {
  const board = boardA();
  const lines = JSON.parse(String(board));
  const labels = [...new Set(lines.flat())];
  const renamed = nim.Board.fromLines(lines.map((line) => line.map((l) => 20 - labels.indexOf(l))));
  const [a] = nim.normalForm(board);
  const [b] = nim.normalForm(renamed);
  assert.equal(a.kind, 'general');
  assert.equal(a.fingerprint, b.fingerprint);
  assert.equal(a.lineCount, 8);
  // Board B: as many dots and lines, another game.
  const other = nim.Board.triangle(4).play([1]).play([4]);
  assert.notEqual(nim.normalForm(other)[0].fingerprint, a.fingerprint);
});

test('twins and moves', () => {
  const heap = nim.Board.heaps([10]);
  assert.equal(nim.twinClasses(heap).length, 1);
  assert.equal(nim.rawMoveCount(heap), 1023);
  assert.equal(heap.moves().length, 10);
});

/** The uneven board of the choosing figure: a triangle of side 6 without ten dots. */
function uneven() {
  let board = nim.Board.triangle(6);
  for (const label of [0, 1, 2, 3, 4, 6, 10, 13, 14, 19]) board = board.play([label]);
  return nim.Board.fromLines(JSON.parse(String(board)), board.layout());
}

test('colour refinement on board A and the whole triangle', () => {
  const a = nim.labelling(boardA());
  assert.equal(a.rounds.length, 4); // the start and three rounds
  assert.equal(a.rounds.at(-1).cells, 8);
  assert.equal(a.fingerprint, nim.normalForm(boardA())[0].fingerprint);
  // Every round says how each line got its colour; the first leaves the dots alone.
  assert.equal(a.rounds[0].lineRecipes.length, 0);
  assert.equal(a.rounds[1].classRecipes.length, 0);
  assert.equal(a.rounds[2].classRecipes.length, a.drawing.classSizes.length);
  for (const round of a.rounds.slice(1)) {
    const colours = Array.from(round.lineColours);
    const key = (r) => `${r.old}|${Array.from(r.with)}`;
    const recipes = round.lineRecipes.map(key);
    for (let i = 0; i < colours.length; i++) {
      for (let j = 0; j < colours.length; j++) assert.equal(colours[i] === colours[j], recipes[i] === recipes[j]);
    }
  }
  const triangle = nim.labelling(nim.Board.triangle(4));
  assert.ok(triangle.rounds.at(-1).cells < 9);
});

/** Every numbering of the tree, by choosing every line of every group in turn. */
function walk(board, path = [], out = []) {
  const node = nim.chooseLines(board, path);
  if (node.end) out.push({ path, writeup: node.end.writeup, fingerprint: node.end.part.fingerprint });
  else for (const line of node.branch) walk(board, [...path, line], out);
  return out;
}

test('choosing by hand ends in the engine\'s write-up', () => {
  for (const board of [nim.Board.triangle(4), uneven()]) {
    const all = walk(board);
    const run = nim.engineRun(board);
    assert.equal(all.length, run.tree);
    const smallest = all.reduce((best, n) => (n.writeup < best.writeup ? n : best));
    assert.equal(smallest.writeup, run.writeup);
    assert.equal(smallest.fingerprint, nim.normalForm(board)[0].fingerprint);
    for (const event of run.events.filter((e) => e.kind === 'numbering')) {
      assert.ok(all.some((n) => n.writeup === event.writeup && n.path.join() === Array.from(event.path).join()));
    }
  }
  // The whole triangle: every numbering writes it the same way.
  assert.equal(new Set(walk(nim.Board.triangle(4)).map((n) => n.writeup)).size, 1);
  // The uneven board: two different write-ups, and the engine improves on its first.
  assert.equal(new Set(walk(uneven()).map((n) => n.writeup)).size, 2);
  assert.ok(nim.engineRun(uneven()).events.some((e) => e.verdict === 'better'));
  assert.throws(() => nim.chooseLines(nim.Board.triangle(4), [0]), /not in the group/);
});
