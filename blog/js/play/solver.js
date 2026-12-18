// Asks the engine in a Web Worker (worker.js) and remembers the answers.
//
// The page says what it wants shown, most important first, with want(); the
// solver asks the worker one question at a time and calls onUpdate whenever
// an answer arrives or it starts to look busy. The engine cannot be
// interrupted from outside, so a question nobody wants any more is given a
// moment to finish (keeping the worker and its cache) and otherwise the
// worker is ended and a fresh one started. stop() does the same at once.

const CACHE_LIMIT = 4000;

export class Solver {
  /**
   * @param {object} options
   * @param {() => void} options.onUpdate   called after every change of state
   * @param {number} [options.slowMs=300]   when a question counts as slow (shows "thinking")
   * @param {number} [options.graceMs=700]  how long an unwanted question may run on
   */
  constructor({ onUpdate = () => {}, slowMs = 300, graceMs = 700 } = {}) {
    this.onUpdate = onUpdate;
    this.slowMs = slowMs;
    this.graceMs = graceMs;
    this.answers = new Map(); // key -> { value } | { error }
    this.stopped = new Set(); // keys the reader stopped
    this.wanted = []; // [{ key, message }]
    this.running = undefined; // { key, id, since }
    this.serial = 0;
    this.restarts = 0;
    this.log = []; // { kind, dots, ms }, for the curious
    globalThis.playTimings = this.log;
    this.#start();
  }

  /** A question: `kind` as in worker.js, `pos` from model.position(), extra fields for the worker. */
  static question(kind, pos, extra = {}) {
    return { key: `${kind}|${pos.key}|${JSON.stringify(extra)}`, message: { kind, lines: pos.lines, ...extra } };
  }

  /** The answer to a question, if known: { value } or { error }. */
  answer(question) {
    return this.answers.get(question.key);
  }

  isStopped(question) {
    return this.stopped.has(question.key);
  }

  /** Whether a wanted question has been running for a while. */
  get thinking() {
    return !!this.running && this.wanted.some((q) => q.key === this.running.key) && performance.now() - this.running.since >= this.slowMs;
  }

  /** How long the current question has been running, in milliseconds. */
  get elapsed() {
    return this.running ? performance.now() - this.running.since : 0;
  }

  /** Sets what to work on, most important first. */
  want(questions) {
    this.wanted = questions;
    this.#schedule();
  }

  /** Ends the current search and leaves the questions wanted now unanswered until resume(). */
  stop() {
    for (const q of this.wanted) if (!this.answers.has(q.key)) this.stopped.add(q.key);
    if (this.running) this.#restart();
    this.onUpdate();
  }

  /** Asks again whatever stop() left unanswered. */
  resume() {
    this.stopped.clear();
    this.#schedule();
  }

  #start() {
    this.worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
    this.worker.onmessage = ({ data }) => this.#answered(data);
    this.worker.onerror = (event) => {
      event.preventDefault?.();
      const running = this.running;
      if (running) this.answers.set(running.key, { error: event.message || 'The solver stopped with an error.' });
      this.#restart();
      this.#schedule();
    };
  }

  #restart() {
    this.worker.terminate();
    this.running = undefined;
    clearTimeout(this.timer);
    this.restarts += 1;
    this.#start();
  }

  #answered({ id, value, error, ms }) {
    const running = this.running;
    if (!running || running.id !== id) return;
    this.running = undefined;
    clearTimeout(this.timer);
    this.answers.set(running.key, error === undefined ? { value } : { error });
    if (this.answers.size > CACHE_LIMIT) this.answers.delete(this.answers.keys().next().value);
    this.log.push({ kind: running.kind, dots: running.dots, ms: Math.round(ms) });
    if (this.log.length > 200) this.log.shift();
    this.#schedule();
  }

  #schedule() {
    clearTimeout(this.timer);
    const open = this.wanted.filter((q) => !this.answers.has(q.key) && !this.stopped.has(q.key));
    if (this.running) {
      const stillWanted = open.some((q) => q.key === this.running.key);
      if (!stillWanted && open.length > 0) {
        // Give it a moment: if it answers in time, the worker's cache survives.
        const left = this.graceMs - (performance.now() - this.running.since);
        if (left <= 0) {
          this.#restart();
          return this.#schedule();
        }
        this.timer = setTimeout(() => this.#schedule(), left);
      } else if (stillWanted) {
        // Tell the page once it starts to look slow.
        const left = this.slowMs - (performance.now() - this.running.since);
        if (left > 0) this.timer = setTimeout(() => this.onUpdate(), left + 5);
      }
      this.onUpdate();
      return;
    }
    const next = open[0];
    if (next) {
      const id = ++this.serial;
      const dots = new Set(next.message.lines.flat()).size;
      this.running = { key: next.key, id, since: performance.now(), kind: next.message.kind, dots };
      this.worker.postMessage({ id, ...next.message });
      this.timer = setTimeout(() => this.onUpdate(), this.slowMs + 5);
    }
    this.onUpdate();
  }
}
