// Checks the plain parts of the play page's background (js/play/background.js)
// under node: sizing, the orbits, the frame steps and colour parsing. The
// shader itself is checked in a browser.

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import {
  BASIN_VARIABLES, BUDGET, MAX_ROOTS, MIN_QUALITY, ORBIT_RADIUS, ORBIT_SECONDS, PIXEL,
  createBackground, packRoots, parseColour, resolution,
} from '../js/play/background.js';

test('the field has one texel per few pixels, in the canvas shape, within the budget', () => {
  // 12 roots on a 1400 × 900 window give one texel per 3 px.
  assert.deepEqual(resolution(12, 1400, 900), [Math.round(1400 / PIXEL), Math.round(900 / PIXEL)]);
  for (const count of [0, 1, 12, 40, 128]) {
    for (const [w, h] of [[360, 640], [1280, 800], [5000, 1000], [1, 1]]) {
      const [x, y] = resolution(count, w, h);
      assert.ok(x >= 1 && y >= 1);
      assert.ok(x * y * Math.max(1, count) <= BUDGET * 1.01 || x * y <= (w * h) / PIXEL ** 2 + w + h);
    }
  }
  assert.ok(resolution(128, 1400, 900)[0] < resolution(12, 1400, 900)[0]);
  for (const aspect of [0.5, 1, 1.6, 3]) {
    const [x, y] = resolution(1, 4000 * aspect, 4000);
    assert.ok(Math.abs(x / y - aspect) < 0.01, `${aspect}: ${x}×${y}`);
  }
  // The lowest quality is texels of 12 px.
  const [x] = resolution(1, 1200, 600, MIN_QUALITY);
  assert.equal(x, 100);
  assert.deepEqual(resolution(5, 0, 300), [1, 1]);
});

test('roots orbit their dots', () => {
  const at = (points, t) => {
    const out = new Float32Array(2 * MAX_ROOTS);
    packRoots(points, t, out);
    return Array.from(out.slice(0, 2 * points.length));
  };
  const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
  const p = [[40, -20]];
  assert.ok(Math.abs(dist(at(p, 0), p[0]) - ORBIT_RADIUS) < 1e-4);
  assert.ok(dist(at(p, 0), at(p, ORBIT_SECONDS)) < 1e-3);
  assert.ok(dist(at(p, 0), at(p, ORBIT_SECONDS / 2)) > 5);
  // Staggered by index, or by a stable id when one is given.
  const two = at([[0, 0], [0, 0]], 0);
  assert.ok(dist(two.slice(0, 2), two.slice(2)) > 1);
  assert.deepEqual(at([[5, 5, 7]], 3), at([[1, 1], [5, 5, 7]], 3).slice(2));
  // At most MAX_ROOTS, and the rest of the buffer zeroed.
  const out = new Float32Array(2 * MAX_ROOTS).fill(9);
  const many = Array.from({ length: 200 }, (_, i) => [i, i]);
  assert.equal(packRoots(many, 1, out), MAX_ROOTS);
  assert.equal(packRoots([[1, 2]], 1, out), 1);
  assert.ok(out.slice(2).every((v) => v === 0));
  assert.equal(packRoots([], 0, out), 0);
});

test('colours parse from the forms getComputedStyle returns', () => {
  const near = (a, b) => a.every((v, i) => Math.abs(v - b[i] / 255) < 1e-6);
  assert.ok(near(parseColour(' #3c163e'), [0x3c, 0x16, 0x3e]));
  assert.ok(near(parseColour('#abc'), [0xaa, 0xbb, 0xcc]));
  assert.ok(near(parseColour('#102030ff'), [0x10, 0x20, 0x30]));
  assert.ok(near(parseColour('rgb(12, 11, 16)'), [12, 11, 16]));
  assert.ok(near(parseColour('rgba(12 11 16 / 0.5)'), [12, 11, 16]));
  assert.equal(parseColour(''), null);
  assert.equal(parseColour('teal'), null);
  assert.equal(parseColour('#12345'), null);
});

test('the theme defines every basin tint', () => {
  const css = readFileSync(new URL('../css/theme.css', import.meta.url), 'utf8');
  const expected = ['#3c163e', '#162a5c', '#103c3a', '#402a14'];
  BASIN_VARIABLES.forEach((name, i) => {
    const m = new RegExp(`${name}:\\s*([^;]+);`).exec(css);
    assert.ok(m, `${name} missing from theme.css`);
    assert.equal(m[1].trim().toLowerCase(), expected[i]);
  });
});

test('without WebGL 2 it does nothing', () => {
  const canvas = { getContext: () => null };
  const background = createBackground(canvas);
  assert.equal(background.supported, false);
  background.setMode('newton');
  background.setRoots([[1, 2]]);
  background.resize();
  background.destroy();
  assert.equal(background.mode, 'none');
});
