// Runs the studio's questions in a Web Worker (worker.js), one at a time.
//
// The studio decides what it wants to know (studio.queries(), most
// important first) and accepts the answers (studio.answer). This file only
// carries them: it posts the first open question to the worker, tells the
// studio which question is running and since when (for "thinking"), and
// hands each answer back. The engine cannot be interrupted from outside,
// so a question nobody wants any more is given a moment to finish (which
// keeps the worker and its cache) and otherwise the worker is ended and a
// fresh one started. stop() does the same at once.

const GRACE_MS = 700;

export class Solver {
  /**
   * @param {object} studio   the engine's Studio
   * @param {object} options
   * @param {() => number} options.clock     the page's clock in seconds
   * @param {() => void} options.onChange    called when the page should redraw (and call update)
   */
  constructor(studio, { clock, onChange }) {
    this.studio = studio;
    this.clock = clock;
    this.onChange = onChange;
    this.running = undefined; // { id, since, dots }
    this.restarts = 0;
    this.log = []; // { dots, ms, kind }, for the curious
    globalThis.playTimings = this.log;
    this.#start();
  }

  /** Asks the worker the most important open question, if it is free. */
  update() {
    const open = JSON.parse(this.studio.queries());
    clearTimeout(this.timer);
    if (this.running) {
      if (open.some((q) => q.id === this.running.id)) return;
      // Not wanted any more: give it a moment, then end it.
      const left = GRACE_MS - (performance.now() - this.running.started);
      if (left <= 0) {
        this.#restart();
        return this.update();
      }
      // Redraw then, which asks again (onChange leads back to update).
      this.timer = setTimeout(() => this.onChange(), left);
      return;
    }
    const next = open[0];
    if (!next) return;
    this.running = { id: next.id, since: this.clock(), started: performance.now(), dots: next.dots, kind: Object.keys(next.query)[0] };
    this.studio.solving(next.id, this.running.since);
    this.worker.postMessage({ id: next.id, query: next.query });
  }

  /** Ends the current search; the studio leaves what is wanted now unasked until resumed. */
  stop() {
    this.studio.command(this.clock(), 'stop', '');
    if (this.running) this.#restart();
  }

  #start() {
    this.worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
    this.worker.onmessage = ({ data }) => this.#answered(data);
    this.worker.onerror = (event) => {
      event.preventDefault?.();
      const running = this.running;
      this.#restart();
      if (running) this.studio.failed(this.clock(), running.id, event.message || 'The solver stopped with an error.');
      this.onChange();
    };
  }

  #restart() {
    this.worker.terminate();
    this.running = undefined;
    this.studio.solving(undefined, 0);
    clearTimeout(this.timer);
    this.restarts += 1;
    this.#start();
  }

  #answered({ id, answer, error, ms }) {
    const running = this.running;
    if (!running || running.id !== id) return;
    this.running = undefined;
    this.studio.solving(undefined, 0);
    const now = this.clock();
    if (error === undefined) {
      this.studio.answer(now, id, answer);
    } else {
      this.studio.failed(now, id, error);
      // A panic may leave the engine in a bad state: start afresh.
      this.#restart();
    }
    this.log.push({ kind: running.kind, dots: running.dots, ms: Math.round(ms) });
    if (this.log.length > 200) this.log.shift();
    this.onChange();
  }
}
