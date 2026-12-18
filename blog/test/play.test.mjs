// Checks the play page's engine side under node: the Studio binding that
// js/play/* drives, the way the page drives it. npm test (after sh build.sh).
// The studio's own rules are tested in Rust (crates/nim_studio); this file
// checks what the page relies on: links from the old page still open, the
// touch tools work, questions and answers flow through JSON, and files and
// settings come back as they were saved.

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

// Links made by the page before the studio moved into the engine.
const OLD = {
  five: '1.BQAAFAAUAB0aIU8DAwAAAAICAAMAAgA', // 5 dots, lines [0,1,2], [2,3], [0,3,4]
  empty: '1.AAA',
  rect34: '1.DB0TABQAFBQnABQAFBQnABQAFBQnABQAFAcEAAICAgQBAgICBAICAgIDAAAAAwMAAAMGAAADCQAA',
};

/** A studio on a 1000 × 800 board, as the page sets it up. */
function studio() {
  const s = new nim.Studio();
  s.resize(1000, 800, 60, 60);
  return s;
}

let clock = 0;
const now = () => (clock += 0.05);
const view = (s) => JSON.parse(s.view(now()));
const counts = (s) => view(s).edit.counts;
const live = (s) => view(s).board.dots.filter((d) => d.live);

/** Answers every open question at once, as the worker would. */
function answerAll(s) {
  let n = 0;
  for (let round = 0; round < 20; round++) {
    const open = JSON.parse(s.queries());
    if (!open.length) return n;
    for (const { id, query } of open) {
      assert.ok(s.answer(now(), id, nim.solveQuery(JSON.stringify(query))));
      n++;
    }
  }
  throw new Error('the questions never ran out');
}

const tap = (s, x, y, button = 0, touch = true) => {
  s.pointerDown(now(), x, y, button, false, touch);
  s.pointerUp(now(), x, y, button);
};
const swipe = (s, points, touch = true) => {
  s.pointerDown(now(), ...points[0], 0, false, touch);
  for (const [x, y] of points.slice(1)) {
    // In small steps, as a finger moves.
    for (let k = 1; k <= 8; k++) s.pointerMove(now(), x, y, false, touch);
  }
  s.pointerUp(now(), ...points.at(-1), 0);
};

test('links made by the old page open as they were', () => {
  const s = studio();
  assert.ok(s.openLink(now(), OLD.five, false));
  assert.equal(counts(s), '5 dots and 3 lines.');
  assert.equal(s.link(), OLD.five, 'the same board gives the same link');
  assert.ok(s.openLink(now(), OLD.rect34, false));
  assert.equal(counts(s), '12 dots and 7 lines.');
  assert.ok(s.openLink(now(), OLD.empty, false));
  assert.equal(counts(s), '0 dots and 0 lines.');
  // A broken link changes nothing and says so.
  assert.ok(s.openLink(now(), OLD.five, false));
  assert.equal(s.openLink(now(), '1.@@@', true), false);
  assert.equal(counts(s), '5 dots and 3 lines.');
  assert.equal(view(s).notice.error, true);
  // Opening a link over a board can be undone.
  assert.ok(s.openLink(now(), OLD.rect34, true));
  assert.ok(s.command(now(), 'undo', ''));
  assert.equal(counts(s), '5 dots and 3 lines.');
});

test('a board drawn with the touch tools', () => {
  const s = studio();
  s.command(now(), 'clear', '');
  // Dot: a tap on empty space adds a dot.
  const spots = [[200, 300], [320, 300], [440, 300], [320, 180], [560, 460], [620, 360]];
  for (const [x, y] of spots) tap(s, x, y);
  assert.equal(counts(s), '6 dots and 0 lines.');
  // Line: a swipe from a dot across others draws a line through them,
  // also when they are not in a row.
  s.command(now(), 'tool', 'line');
  swipe(s, [spots[0], spots[1], spots[2]]);
  swipe(s, [spots[3], spots[1]]);
  swipe(s, [spots[2], spots[4], spots[5]]);
  assert.equal(counts(s), '6 dots and 3 lines.');
  assert.ok(view(s).board.lines.some((line) => line.live?.closed), 'a line not in a row is drawn as a hull');
  // Move: dragging a dot moves it, dragging empty space moves the view.
  s.command(now(), 'tool', 'move');
  const before = live(s).find((d) => Math.hypot(d.x - 560, d.y - 460) < 30);
  swipe(s, [[before.x, before.y], [before.x - 40, before.y + 40]]);
  const after = live(s).find((d) => d.id === before.id);
  assert.ok(Math.hypot(after.x - before.x + 40, after.y - before.y - 40) < 1, 'the dot follows the finger');
  swipe(s, [[900, 700], [950, 700]]);
  const panned = live(s).find((d) => d.id === before.id);
  assert.ok(Math.abs(panned.x - after.x - 50) < 1, 'the view follows the finger');
  // Erase: a tap deletes the dot under it, a tap on nothing says what to do.
  s.command(now(), 'tool', 'erase');
  tap(s, panned.x, panned.y);
  assert.equal(counts(s), '5 dots and 3 lines.');
  tap(s, 10, 10);
  assert.match(view(s).notice.text, /Tap a dot or a line/);
  // Undo and redo go step by step.
  s.command(now(), 'undo', '');
  assert.equal(counts(s), '6 dots and 3 lines.');
  s.command(now(), 'redo', '');
  assert.equal(counts(s), '5 dots and 3 lines.');
});

test('a tap that does not fit the pick is ignored while playing', () => {
  const s = studio();
  s.loadPreset(now(), 'rect', ['3', '3']);
  s.command(now(), 'mode', 'play');
  const dots = live(s);
  const [a, far] = [dots[0], dots.find((d) => d.x !== dots[0].x && d.y !== dots[0].y)];
  tap(s, a.x, a.y);
  tap(s, far.x, far.y);
  const picked = view(s).board.dots.filter((d) => d.selected).map((d) => d.id);
  assert.deepEqual(picked, [a.id]);
});

test('questions and answers flow through JSON in any order', () => {
  const s = studio();
  s.command(now(), 'live', '');
  const open = JSON.parse(s.queries());
  assert.ok(open.length > 0);
  assert.equal(view(s).analysis.blocks[0].kind, 'text');
  // Answers out of order, then a stale one after the board changed.
  for (const { id, query } of [...open].reverse()) s.answer(now(), id, nim.solveQuery(JSON.stringify(query)));
  answerAll(s);
  assert.match(JSON.stringify(view(s).analysis.blocks), /"nimber":4/, 'the 3 × 4 rectangle has nimber ∗4');
  const stale = JSON.parse(s.queries());
  assert.equal(stale.length, 0, 'nothing is asked twice');
  s.loadPreset(now(), 'rect', ['2', '3']);
  const fresh = JSON.parse(s.queries());
  assert.ok(fresh.length > 0);
  assert.equal(s.answer(now(), open[0].id, nim.solveQuery(JSON.stringify(open[0].query))), false, 'a stale answer is refused');
  // An answer that never comes leaves the question open.
  assert.deepEqual(JSON.parse(s.queries()).map((q) => q.id), fresh.map((q) => q.id));
  // Stop leaves what is wanted unasked until resumed.
  s.command(now(), 'stop', '');
  assert.equal(JSON.parse(s.queries()).length, 0);
  assert.ok(view(s).analysis.blocks.some((b) => b.kind === 'stopped'));
  s.command(now(), 'resume', '');
  assert.deepEqual(JSON.parse(s.queries()).map((q) => q.id), fresh.map((q) => q.id));
  // A failure is said, and the question is not asked again.
  s.failed(now(), fresh[0].id, 'out of memory');
  assert.ok(!JSON.parse(s.queries()).some((q) => q.id === fresh[0].id));
  assert.match(JSON.stringify(view(s).analysis.blocks), /out of memory/);
});

test('a game against the bot, the bot moving first', () => {
  const s = studio();
  s.command(now(), 'opponent', 'bot');
  s.command(now(), 'bot-first', 'yes');
  s.command(now(), 'mode', 'play');
  let turns = 0;
  for (; turns < 40; turns++) {
    answerAll(s);
    clock += 1; // past the bot's pause
    s.tick(now());
    const shown = view(s);
    if (shown.status.tone) break;
    if (!shown.play.canTake && live(s).length && /Your move/.test(shown.play.turn)) {
      const d = live(s)[0];
      tap(s, d.x, d.y, 0, false);
      assert.ok(s.command(now(), 'take', ''));
    }
  }
  const shown = view(s);
  // A 3 × 4 rectangle has nimber ∗4, so the bot, moving first, wins.
  assert.equal(shown.status.tone, 'lose');
  assert.match(shown.status.text.join(''), /bot took the last dot and wins/);
});

test('files and settings come back as they were', () => {
  const s = studio();
  s.openLink(now(), OLD.five, false);
  s.command(now(), 'opponent', 'bot');
  s.command(now(), 'tool', 'erase');
  const file = s.file();
  const settings = s.settings();
  const t = studio();
  t.restore(settings);
  assert.ok(t.openFile(now(), 'five.json', file));
  assert.equal(counts(t), '5 dots and 3 lines.');
  assert.equal(t.link(), OLD.five);
  assert.equal(view(t).tool, 'erase');
  assert.equal(view(t).play.opponent, 'bot');
  assert.equal(t.openFile(now(), 'broken.json', '{"nodes": 3}'), false);
  assert.equal(view(t).notice.error, true);
});

test('the dots in play for the background', () => {
  const s = studio();
  const flat = Array.from(s.dotsInPlay());
  assert.equal(flat.length, 12 * 3);
  const dots = live(s);
  assert.deepEqual(flat.slice(0, 3).map(Math.round), [Math.round(dots[0].x), Math.round(dots[0].y), dots[0].id]);
});
