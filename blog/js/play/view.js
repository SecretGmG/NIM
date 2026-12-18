// Draws the board as the studio describes it (the `board` part of
// Studio.view(), everything already in pixels of the board element) into an
// SVG, with the same classes and look as the article's boards. It decides
// nothing: which dots are picked, ringed or dimmed comes from the studio.
//
// It also serves the background behind the board (background.js, a canvas
// with the id "background"): dotsInPlay() gives the positions of the dots
// still in play in CSS pixels of that canvas, and onDotsChange(callback)
// calls back whenever they move (an edit, a move in the game, a pan, a zoom
// or a resize).

const SVG = 'http://www.w3.org/2000/svg';

const svg = (tag, attributes = {}) => {
  const el = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attributes)) el.setAttribute(key, value);
  return el;
};

const round = (v) => Math.round(v * 10) / 10;
const pathData = ({ points, closed }) =>
  `M${points.map(([x, y]) => `${round(x)} ${round(y)}`).join('L')}${closed ? 'Z' : ''}`;

export class BoardView {
  /**
   * @param {HTMLElement} parent   the box the board fills
   * @param {HTMLCanvasElement} [background]   the canvas behind the board
   */
  constructor(parent, background) {
    this.background = background;
    this.el = svg('svg', { class: 'board play-board', tabindex: 0, role: 'application', 'aria-roledescription': 'board' });
    this.boil = svg('g', { class: 'boil' });
    this.layers = {};
    for (const name of ['fills', 'tracks', 'preview', 'nodes', 'overlay']) {
      this.layers[name] = svg('g', { class: `layer-${name}` });
      this.boil.append(this.layers[name]);
    }
    this.el.append(this.boil);
    parent.append(this.el);
    this.nodes = new Map(); // id -> { g, dot, ring, letter }
    this.dots = []; // [[x, y, id], …] of the dots in play, last drawn
    this.dotsKey = '';
    this.listeners = new Set();
  }

  /** The board element's size in CSS pixels. */
  get size() {
    const r = this.el.getBoundingClientRect();
    return { width: r.width, height: r.height, left: r.left, top: r.top };
  }

  /** A point of the page (clientX, clientY) in pixels of the board. */
  local(clientX, clientY) {
    const { left, top } = this.size;
    return [clientX - left, clientY - top];
  }

  // ---- the background ----

  /** The dots in play as [x, y, id] in CSS pixels of the background canvas. */
  dotsInPlay() {
    if (!this.background) return this.dots.map((d) => [...d]);
    const board = this.el.getBoundingClientRect();
    const canvas = this.background.getBoundingClientRect();
    const [dx, dy] = [board.left - canvas.left, board.top - canvas.top];
    return this.dots.map(([x, y, id]) => [x + dx, y + dy, id]);
  }

  /** Calls `callback(dotsInPlay())` whenever the dots in play move; returns a function that stops it. */
  onDotsChange(callback) {
    this.listeners.add(callback);
    return () => this.listeners.delete(callback);
  }

  /** Tells the background that the board itself moved on the page (a resize). */
  moved() {
    for (const callback of this.listeners) callback(this.dotsInPlay());
  }

  #dotsChanged(dots) {
    const key = dots.map(([x, y, id]) => `${round(x)},${round(y)},${id}`).join(' ');
    if (key === this.dotsKey) return;
    this.dotsKey = key;
    this.dots = dots;
    for (const callback of this.listeners) callback(this.dotsInPlay());
  }

  // ---- drawing ----

  /** Draws the `board` part of Studio.view(). */
  render(board) {
    const r = board.radius;
    this.el.style.cursor = board.cursor;
    this.el.classList.toggle('moving', board.moving);
    this.el.classList.toggle('kbd', board.keyboard);
    this.el.setAttribute('aria-label', board.label);
    this.el.style.setProperty('--line-width', `${board.lineWidth}px`);

    // Lines: the whole line faintly where dots are taken, the rest in play.
    const fills = [];
    const tracks = [];
    for (const line of board.lines) {
      if (line.full) tracks.push(svg('path', { class: 'track', d: pathData(line.full), 'stroke-width': board.lineWidth }));
      if (!line.live) continue;
      const classes = ['track', 'live'];
      if (line.selected) classes.push('chosen', 'picked-line');
      if (line.hovered) classes.push('hovered');
      if (line.faded) classes.push('faded');
      if (line.live.closed) fills.push(svg('path', { class: `hull${line.selected ? ' chosen' : ''}${line.faded ? ' faded' : ''}`, d: pathData(line.live) }));
      tracks.push(svg('path', { class: classes.join(' '), d: pathData(line.live), 'stroke-width': board.lineWidth }));
    }
    this.layers.fills.replaceChildren(...fills);
    this.layers.tracks.replaceChildren(...tracks);

    // Dots, kept between frames so that a drag stays smooth.
    const seen = new Set();
    const live = [];
    for (const d of board.dots) {
      seen.add(d.id);
      let node = this.nodes.get(d.id);
      if (!node) {
        const g = svg('g', { class: 'node', 'data-id': d.id });
        node = { g, ring: svg('circle', { class: 'ring' }), dot: svg('circle', { class: 'dot' }), letter: svg('text', { class: 'label' }) };
        g.append(node.ring, node.dot, node.letter);
        this.nodes.set(d.id, node);
        this.layers.nodes.append(g);
      }
      node.g.setAttribute('transform', `translate(${round(d.x)} ${round(d.y)})`);
      node.dot.setAttribute('r', round(d.live ? r : r * 0.5));
      node.ring.setAttribute('r', round(r + 6));
      const classes = ['node'];
      if (!d.live) classes.push('taken');
      for (const [flag, name] of [['selected', 'selected'], ['addable', 'can-add'], ['blocked', 'blocked'], ['focus', 'focus'],
        ['flash', 'flash'], ['hint', 'hint'], ['preview', 'preview'], ['hovered', 'hovered'], ['stroke', 'on-stroke']]) {
        if (d[flag]) classes.push(name);
      }
      if (d.part !== null && d.part !== undefined) classes.push(`part-${d.part % 6}`);
      if (d.last) classes.push(`last-${d.last === 'bot' ? 'bot' : d.last.slice(1)}`);
      node.g.setAttribute('class', classes.join(' '));
      node.letter.textContent = d.letter;
      node.letter.style.fontSize = `${round(Math.max(9, Math.min(18, r * 0.9)))}px`;
      if (d.live) live.push([d.x, d.y, d.id]);
    }
    for (const [id, node] of this.nodes) {
      if (!seen.has(id)) {
        node.g.remove();
        this.nodes.delete(id);
      }
    }

    // A line being drawn, a line the selection would make, the selection box.
    const preview = [];
    if (board.stroke) preview.push(svg('path', { class: 'stroke-preview', d: pathData({ points: board.stroke, closed: false }), 'stroke-width': board.lineWidth }));
    if (board.guide) preview.push(svg('path', { class: 'guide', d: pathData(board.guide) }));
    this.layers.preview.replaceChildren(...preview);
    const overlay = [];
    if (board.marquee) {
      const [x, y, width, height] = board.marquee;
      overlay.push(svg('rect', { class: 'marquee', x, y, width, height }));
    }
    this.layers.overlay.replaceChildren(...overlay);

    this.#dotsChanged(live);
  }
}
