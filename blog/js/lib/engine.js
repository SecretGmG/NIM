// Loads the engine (WebAssembly) once for the whole page.
//
//   const nim = await loadEngine();
//   const board = nim.Board.rect(3, 3);
//   nim.nimber(board);           // 0
//
// `nim` is the wasm-bindgen module: see dist/pkg/nim_web.d.ts for every
// binding, and crates/nim_web/src for their documentation. All figures share
// one solver, so whatever one figure computes is cached for the others.

import init, * as wasm from '../../pkg/nim_web.js';

/** How long things took, in milliseconds, for the curious (and for us). */
export const timings = {};
globalThis.nimTimings = timings;

let loading;

/** The engine module, loaded on first use. */
export function loadEngine() {
  loading ??= (async () => {
    const started = performance.now();
    await init();
    timings.load = performance.now() - started;
    return wasm;
  })();
  return loading;
}

/** Runs `f` and records how long it took under `timings[name]` (first run only). */
export function timed(name, f) {
  const started = performance.now();
  const result = f();
  timings[name] ??= performance.now() - started;
  return result;
}

/** Plain-JavaScript view of a board, for drawing. */
export function boardData(board) {
  const lines = [];
  for (let i = 0; i < board.lineCount(); i++) lines.push(Array.from(board.line(i)));
  return {
    labels: Array.from(board.labels()),
    live: new Set(board.nodes()),
    lines,
    xy: Array.from(board.layout()),
  };
}
