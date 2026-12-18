// The solver of NIM Studio, in a Web Worker so that a long search never
// freezes the page. It loads its own copy of the engine and keeps its cache
// for as long as the page keeps this worker (see solver.js). It answers one
// query at a time with the engine's solveQuery; what to ask, and what the
// answer means, is decided by the studio (crates/nim_studio/src/query.rs).
//
// Message in:  { id, query }          (query as listed by Studio.queries)
// Message out: { id, answer, ms }     (answer as JSON text for Studio.answer)
//          or  { id, error, ms }

import init, { solveQuery } from '../../pkg/nim_web.js';

const ready = init();

self.onmessage = async ({ data }) => {
  await ready;
  const started = performance.now();
  try {
    const answer = solveQuery(JSON.stringify(data.query));
    self.postMessage({ id: data.id, answer, ms: performance.now() - started });
  } catch (error) {
    self.postMessage({ id: data.id, error: String(error?.message ?? error), ms: performance.now() - started });
  }
};
