// Draws a board as SVG and lets the reader pick nodes.
//
//   const view = new BoardView(el, { board, interactive: true });
//   view.onSelect = (labels) => { ... };   // the picked nodes changed
//   view.setBoard(board.play(view.selection));
//   view.mark([3, 4], 'hint');             // colour nodes: hint, bot, selected, …
//
// Picking: click or tap nodes, or drag across them; Tab to the board, arrow
// keys to move, Enter or Space to pick. Only nodes that still fit on one line
// with the picked ones can be added; picking another node starts afresh.

import { boardData } from './engine.js';

const SVG = 'http://www.w3.org/2000/svg';
const UNIT = 64; // pixels between neighbouring nodes
const R = 17; // node radius
const TRACK = 14; // line width

const svg = (tag, attributes = {}) => {
  const el = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attributes)) el.setAttribute(key, value);
  return el;
};

export class BoardView {
  /**
   * @param {HTMLElement} parent  where the drawing goes
   * @param {object} options
   * @param {Board} options.board      the board to draw
   * @param {boolean} [options.interactive=false]  whether nodes can be picked
   * @param {boolean} [options.labels=false]  write each node's label on it
   * @param {boolean} [options.boil=true]  the hand-drawn wobble
   * @param {string} [options.label]  what a screen reader hears for the board
   */
  constructor(parent, { board, interactive = false, labels = false, boil = true, label = 'game board' } = {}) {
    this.interactive = interactive;
    this.showLabels = labels;
    this.onSelect = () => {};
    this.selected = new Set();
    this.marks = new Map(); // class name -> labels
    this.el = svg('svg', { class: `board${interactive ? '' : ' static'}`, role: 'group', 'aria-label': label });
    this.group = svg('g', { class: boil ? 'boil' : 'wobble' });
    this.el.append(this.group);
    parent.append(this.el);
    this.#pauseWhenHidden(boil);
    this.#listen();
    this.setBoard(board);
  }

  /** The picked labels, in increasing order. */
  get selection() {
    return [...this.selected].sort((a, b) => a - b);
  }

  /** Shows `board`. Keeps the drawing if nodes, lines and layout are the same; drops picks of taken nodes. */
  setBoard(board) {
    this.board = board;
    const data = boardData(board);
    const key = [data.labels.join(','), data.lines.map((line) => line.join(',')).join(';'), data.xy.join(',')].join('|');
    if (key !== this.key) {
      this.key = key;
      this.#draw(data);
    }
    this.data = data;
    for (const label of this.selected) if (!data.live.has(label)) this.selected.delete(label);
    this.#update();
  }

  /** Picks exactly `labels` (no checks). */
  setSelection(labels) {
    this.selected = new Set(labels);
    this.#update();
    this.onSelect(this.selection);
  }

  clearSelection() {
    this.setSelection([]);
  }

  /** Adds the CSS class `name` to the nodes `labels` (replacing earlier ones of that name). */
  mark(labels, name) {
    this.marks.set(name, new Set(labels));
    this.#update();
  }

  /** Removes the class `name` from all nodes, or every mark without a name. */
  unmark(name) {
    for (const mark of name ? [name] : [...this.marks.keys()]) {
      this.marks.delete(mark);
      for (const g of this.nodes?.values() ?? []) g.classList.remove(mark);
    }
    this.#update();
  }

  /** Turns picking on or off (e.g. while the bot moves). */
  setInteractive(on) {
    this.interactive = on;
    this.el.classList.toggle('static', !on);
    this.#update();
  }

  // ---- drawing ----

  #draw({ labels, lines, xy }) {
    this.group.replaceChildren();
    const at = (label) => [xy[2 * label] * UNIT, xy[2 * label + 1] * UNIT];
    const xs = labels.map((l) => at(l)[0]);
    const ys = labels.map((l) => at(l)[1]);
    const pad = R + 10;
    const [x0, y0] = [Math.min(...xs) - pad, Math.min(...ys) - pad];
    const [w, h] = [Math.max(...xs) - x0 + pad, Math.max(...ys) - y0 + pad];
    this.el.setAttribute('viewBox', `${x0} ${y0} ${w} ${h}`);
    this.el.style.maxWidth = `${w * 1.5}px`;

    // Each line twice: its whole length, and the stretch between live nodes.
    this.at = at;
    this.tracks = lines.map((line) => {
      const full = svg('path', { class: 'track', d: trackPath(line.map(at)), 'stroke-width': TRACK });
      const live = svg('path', { class: 'track live', 'stroke-width': TRACK });
      this.group.append(full, live);
      return { line, live };
    });

    this.nodes = new Map();
    for (const label of labels) {
      const [x, y] = at(label);
      const g = svg('g', { class: 'node', 'data-label': label, transform: `translate(${x} ${y})`, tabindex: -1 });
      g.append(
        svg('circle', { class: 'hit', r: UNIT * 0.48 }),
        svg('circle', { class: 'ring', r: R + 6 }),
        svg('circle', { class: 'dot', r: R }),
      );
      if (this.showLabels) {
        const text = svg('text', { class: 'label' });
        text.textContent = label;
        g.append(text);
      }
      this.group.append(g);
      this.nodes.set(label, g);
    }
    this.focused = undefined;
  }

  #update() {
    if (!this.nodes) return;
    const { live } = this.data;
    const selection = this.selection;
    const board = this.board;
    for (const { line, live: path } of this.tracks) {
      const left = line.filter((l) => live.has(l));
      path.setAttribute('d', left.length > 1 ? trackPath(left.map(this.at)) : '');
      const chosen = selection.length > 1 && selection.every((l) => line.includes(l));
      path.classList.toggle('chosen', chosen);
    }
    for (const [label, g] of this.nodes) {
      const isLive = live.has(label);
      const picked = this.selected.has(label);
      g.classList.toggle('taken', !isLive);
      g.classList.toggle('selected', picked);
      g.classList.toggle(
        'blocked',
        this.interactive && isLive && !picked && selection.length > 0 && !board.canExtend([...selection, label]),
      );
      for (const [name, labels] of this.marks) g.classList.toggle(name, labels.has(label));
      if (this.interactive && isLive) {
        g.setAttribute('role', 'button');
        g.setAttribute('aria-pressed', String(picked));
        g.setAttribute('aria-label', `node ${label}`);
      } else {
        g.removeAttribute('role');
        g.removeAttribute('aria-pressed');
      }
      if (isLive) g.removeAttribute('aria-hidden');
      else g.setAttribute('aria-hidden', 'true');
    }
    // One tab stop for the whole board (roving tabindex).
    if (this.focused === undefined || !live.has(this.focused)) this.focused = [...live][0];
    for (const [label, g] of this.nodes) {
      g.setAttribute('tabindex', this.interactive && label === this.focused ? 0 : -1);
    }
  }

  // ---- picking ----

  /** Picks or unpicks `label`; `mode` forces adding or removing. */
  #toggle(label, mode) {
    if (!this.interactive || !this.data.live.has(label)) return;
    const picked = this.selected.has(label);
    const add = mode ? mode === 'add' : !picked;
    if (add === picked) return;
    if (!add) this.selected.delete(label);
    else if (this.board.canExtend([...this.selected, label])) this.selected.add(label);
    else if (mode) return; // while dragging, skip nodes that do not fit
    else this.selected = new Set([label]); // start afresh
    this.#update();
    this.onSelect(this.selection);
  }

  #listen() {
    let drag; // 'add' | 'remove' while a pointer is down
    const nodeAt = (event) => {
      const target = event.type === 'pointermove'
        ? document.elementFromPoint(event.clientX, event.clientY)
        : event.target;
      const g = target?.closest?.('.node');
      return g && this.el.contains(g) ? Number(g.dataset.label) : undefined;
    };
    this.el.addEventListener('pointerdown', (event) => {
      const label = nodeAt(event);
      if (label === undefined || !this.interactive || event.button > 0) return;
      event.preventDefault();
      drag = this.selected.has(label) ? 'remove' : 'add';
      this.focused = label;
      this.#toggle(label);
      this.el.setPointerCapture?.(event.pointerId);
    });
    this.el.addEventListener('pointermove', (event) => {
      if (!drag) return;
      const label = nodeAt(event);
      if (label !== undefined) this.#toggle(label, drag);
    });
    const end = () => { drag = undefined; };
    this.el.addEventListener('pointerup', end);
    this.el.addEventListener('pointercancel', end);

    this.el.addEventListener('keydown', (event) => {
      const label = Number(event.target.closest?.('.node')?.dataset.label);
      if (!this.interactive || Number.isNaN(label)) return;
      const directions = { ArrowRight: [1, 0], ArrowLeft: [-1, 0], ArrowDown: [0, 1], ArrowUp: [0, -1] };
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        this.#toggle(label);
      } else if (directions[event.key]) {
        event.preventDefault();
        const next = this.#neighbour(label, directions[event.key]);
        if (next !== undefined) {
          this.focused = next;
          this.#update();
          this.nodes.get(next).focus();
        }
      } else if (event.key === 'Escape') {
        this.clearSelection();
      }
    });
  }

  /** The nearest live node from `label` roughly in direction `[dx, dy]`. */
  #neighbour(label, [dx, dy]) {
    const [x, y] = this.at(label);
    let best;
    let bestScore = Infinity;
    for (const other of this.data.live) {
      if (other === label) continue;
      const [ox, oy] = this.at(other);
      const along = (ox - x) * dx + (oy - y) * dy;
      const across = Math.abs((ox - x) * dy - (oy - y) * dx);
      if (along <= 0 || across > along * 1.5) continue;
      const score = along + 2 * across;
      if (score < bestScore) [best, bestScore] = [other, score];
    }
    return best;
  }

  /** Stops the wobble animation while the board is off screen. */
  #pauseWhenHidden(boil) {
    if (!boil) return;
    new IntersectionObserver(([entry]) => {
      this.group.classList.toggle('boil', entry.isIntersecting);
      this.group.classList.toggle('wobble', !entry.isIntersecting);
    }).observe(this.el);
  }
}

/** A path through the points of one line: a stroke if they are in a row, else an open path through them. */
function trackPath(points) {
  if (points.length === 1) {
    const [x, y] = points[0];
    return `M${x} ${y}h0.01`;
  }
  const [ax, ay] = points[0];
  // The direction of the farthest point from the first.
  let [dx, dy] = [0, 0];
  for (const [x, y] of points) if (Math.hypot(x - ax, y - ay) > Math.hypot(dx, dy)) [dx, dy] = [x - ax, y - ay];
  const length = Math.hypot(dx, dy);
  const straight = points.every(([x, y]) => Math.abs((x - ax) * dy - (y - ay) * dx) / length < 1);
  if (straight) {
    const t = points.map(([x, y]) => (x - ax) * dx + (y - ay) * dy);
    const first = points[t.indexOf(Math.min(...t))];
    const last = points[t.indexOf(Math.max(...t))];
    return `M${first[0]} ${first[1]}L${last[0]} ${last[1]}`;
  }
  const cx = points.reduce((s, [x]) => s + x, 0) / points.length;
  const cy = points.reduce((s, [, y]) => s + y, 0) / points.length;
  const around = [...points].sort((p, q) => Math.atan2(p[1] - cy, p[0] - cx) - Math.atan2(q[1] - cy, q[0] - cx));
  // Go round the points, but leave out the longest step, so the path is open.
  const step = (i) => Math.hypot(around[(i + 1) % around.length][0] - around[i][0], around[(i + 1) % around.length][1] - around[i][1]);
  let gap = 0;
  for (let i = 1; i < around.length; i++) if (step(i) > step(gap)) gap = i;
  const open = [...around.slice(gap + 1), ...around.slice(0, gap + 1)];
  return `M${open.map(([x, y]) => `${x} ${y}`).join('L')}`;
}
