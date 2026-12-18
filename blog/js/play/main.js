// The play page, NIM Studio: draw a board, play it, analyse it. Everything
// the studio does is decided in the engine (crates/nim_studio, through the
// Studio binding in crates/nim_web/src/studio.rs). This file starts the
// pieces and runs the frame loop:
//
//   input.js    mouse, touch, wheel and keys, passed to the studio
//   view.js     draws the board as the studio describes it
//   panel.js    the panel and the lines over the board, and their buttons
//   solver.js   runs the studio's questions in a worker
//   store.js    the board in the address and in localStorage
//   files.js    saving and opening board files, copying the link
//   background.js  the Newton basins behind the board

import { loadEngine } from '../lib/engine.js';
import { createBackground } from './background.js';
import { saveFile, openFile, copyLink } from './files.js';
import { listen } from './input.js';
import { Panel } from './panel.js';
import { Solver } from './solver.js';
import { addressCode, keep, prefer, preference, restore } from './store.js';
import { BoardView } from './view.js';

const $ = (id) => document.getElementById(id);
const started = performance.now();
const clock = () => (performance.now() - started) / 1000;

const nim = await loadEngine();
const studio = new nim.Studio();

// What was kept from the last visit, then the board: the one in the
// address, else the one kept, else the default one. A broken link leaves
// the board kept, with a notice that says what is wrong.
const kept = restore();
if (kept.settings) studio.restore(kept.settings);
const code = addressCode();
if (kept.board && kept.board !== code) studio.openLink(clock(), kept.board, false);
if (code) studio.openLink(clock(), code, false);

const view = new BoardView($('board'), $('background'));
let frame = 0;
let wakeTimer;
let lastKept = '';

/** Redraws on the next frame. */
const changed = () => {
  frame ||= requestAnimationFrame(draw);
};

const solver = new Solver(studio, { clock, onChange: changed });

const panel = new Panel({
  command: (name, value = '') => {
    studio.command(clock(), name, value);
    changed();
  },
  loadPreset: (kind, sizes) => {
    studio.loadPreset(clock(), kind, sizes);
    changed();
  },
  save: () => save(),
  open: () => open(),
  copyLink: async () => {
    studio.command(clock(), 'shared', await copyLink(studio));
    changed();
  },
  stop: () => {
    solver.stop();
    changed();
  },
});

function save() {
  saveFile(studio);
  studio.command(clock(), 'shared', 'saved');
  changed();
}

function open() {
  openFile((name, text) => {
    studio.openFile(clock(), name, text);
    changed();
  });
}

listen({ studio, view, clock, changed, effect: (effect) => (effect === 'save' ? save() : open()) });

function draw() {
  frame = 0;
  const now = clock();
  studio.tick(now);
  // Ask first, so that the view knows what the solver is working on.
  solver.update();
  const shown = JSON.parse(studio.view(now));
  view.render(shown.board);
  panel.render(shown);

  const state = studio.link() + studio.settings();
  if (state !== lastKept) {
    lastKept = state;
    keep(studio);
  }

  clearTimeout(wakeTimer);
  if (shown.wake !== null && shown.wake !== undefined) {
    wakeTimer = setTimeout(changed, Math.max(16, shown.wake * 1000));
  }
}

addEventListener('pagehide', () => keep(studio));
addEventListener('hashchange', () => {
  const next = addressCode();
  if (next && next !== studio.link()) {
    studio.openLink(clock(), next, true);
    changed();
  }
});

// The board fills its box; the status line and the buttons over it are kept clear.
const resize = () => {
  const { width, height } = view.size;
  const top = Math.min($('stage-status').offsetHeight + 16, 96);
  const bottom = $('stage-tools').offsetHeight + 16;
  studio.resize(width, height, top, bottom);
  view.moved();
  changed();
};
new ResizeObserver(resize).observe($('board'));
resize();

// The background is drawn by the page alone: the studio knows nothing about
// it. Its roots are the dots in play, and the choice is kept between visits.
// Without a graphics card that can draw it, or when drawing turns out too
// slow, the page falls back to the plain background and says so.
const WHY_NOT = {
  unsupported: 'This browser cannot draw the Newton basins, so the background is plain.',
  slow: 'The Newton basins were too slow to draw here, so the background is plain now.',
  'context-lost': 'The browser stopped the drawing of the Newton basins, so the background is plain now.',
};
const backgroundButtons = [...$('background-mode').querySelectorAll('button')];
const showBackground = (mode, note = '') => {
  for (const b of backgroundButtons) b.setAttribute('aria-checked', String(b.dataset.background === mode));
  $('background-note').textContent = note;
};
const background = createBackground($('background'), {
  // `?software` lets a browser without a graphics card draw it (for tests).
  software: new URLSearchParams(location.search).has('software'),
  // A fallback is not the reader's choice, so it is not kept: the next visit tries again.
  onFallback: (reason) => showBackground('none', WHY_NOT[reason] ?? WHY_NOT.slow),
});
const setBackground = (mode) => {
  background.setMode(mode);
  showBackground(background.mode, background.mode === mode ? '' : WHY_NOT.unsupported);
};
if (background.supported) {
  view.onDotsChange((dots) => background.setRoots(dots));
  background.setRoots(view.dotsInPlay());
  setBackground(preference('background') === 'none' ? 'none' : 'newton');
  for (const b of backgroundButtons) {
    b.addEventListener('click', () => {
      prefer('background', b.dataset.background);
      setBackground(b.dataset.background);
    });
  }
} else {
  showBackground('none', WHY_NOT.unsupported);
  for (const b of backgroundButtons) b.disabled = b.dataset.background === 'newton';
}

// For the curious (and for testing in a browser console).
globalThis.nimPlay = { studio, view, panel, solver, background, clock, nim };
