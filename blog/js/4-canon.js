// Section 4: Same game, different drawing. Normal forms, and the steps the
// engine takes to reach them (crates/nim_web/src/canon.rs).

import { BoardView, button, choice, figure, h, nimberBadge } from './lib/index.js';

const SVG = 'http://www.w3.org/2000/svg';

function svg(tag, attributes = {}, ...children) {
  const el = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attributes)) el.setAttribute(key, value);
  el.append(...children);
  return el;
}

/** Colour classes c0 … c5 of 4-canon.css: pink, blue, orange, purple, teal, rock. */
const PALETTE = 6;
const paint = (id) => `c${id % PALETTE}`;
const LETTERS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ';

/** The lines the engine kept, as arrays of labels (String(board) is "[[1, 2], …]"). */
const engineLines = (board) => JSON.parse(String(board));

/** The board drawn the same way, but with only the dots and lines still in play. */
const cleaned = (nim, board) => nim.Board.fromLines(engineLines(board), board.layout());

/** A triangle of side 4 without the dots `gone`. */
function triangleWithout(nim, gone) {
  let board = nim.Board.triangle(4);
  for (const label of gone) board = board.play([label]);
  return cleaned(nim, board);
}

function shuffle(array) {
  for (let i = array.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [array[i], array[j]] = [array[j], array[i]];
  }
  return array;
}

const range = (n) => Array.from({ length: n }, (_, i) => i);
const same = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);

/** A fingerprint in four groups, so it reads as one thing. */
const groupedHex = (hex) => hex.match(/.{8}/g).join(' ');

/**
 * The normal form of one part as a little table: for a grid its sorted
 * matrix, otherwise one row per line and one column per twin class.
 * `rowLabels` names the rows (the lines, in the order of the write-up).
 */
function formTable(part, { rowLabels, small = false } = {}) {
  let rows;
  let label;
  if (part.kind === 'grid') {
    const matrix = Array.from(part.matrix);
    const used = matrix.reduce((all, row) => all | row, 0);
    const cols = range(8).reverse().filter((c) => used >> c & 1);
    rows = range(8).reverse().filter((r) => matrix[r]).map((r) => cols.map((c) => matrix[r] >> c & 1));
    label = `grid form: a ${rows.length} by ${cols.length} matrix`;
  } else {
    const k = part.counts.length;
    rows = range(part.lineCount).map((line) => range(k).map((c) => part.incidence[line * k + c]));
    label = part.kind === 'heap'
      ? `a heap of ${part.counts[0]}`
      : `general form: ${part.lineCount} lines, ${k} twin classes`;
  }
  const table = h('div', { class: `form-table${small ? ' small' : ''}`, role: 'img', 'aria-label': label });
  const labelled = Boolean(rowLabels);
  table.style.gridTemplateColumns = `${labelled ? 'auto ' : ''}repeat(${rows[0].length}, 1fr)`;
  rows.forEach((row, r) => {
    if (labelled) table.append(h('span', { class: 'row-label' }, rowLabels[r]));
    for (const on of row) table.append(h('span', { class: on ? 'on' : '' }));
  });
  if (part.kind !== 'grid' && Array.from(part.counts).some((n) => n > 1)) {
    if (labelled) table.append(h('span', { class: 'row-label' }));
    for (const n of part.counts) table.append(h('span', { class: 'count' }, `×${n}`));
  }
  return table;
}

// ---------------------------------------------------------------------------
// Figure 1: rename, turn, mirror or redraw a board; its normal form stays.

figure('#fig-canon-shuffle [data-figure="shuffle"]', (el, nim) => {
  const BOARDS = [
    ['Board A', () => triangleWithout(nim, [0, 6])],
    ['Board B', () => triangleWithout(nim, [1, 4])],
  ];
  let make = BOARDS[0][1];
  let lines;
  let xy;
  let lastPrint;

  const holder = h('div', { class: 'board-holder' });
  const view = new BoardView(holder, { board: make(), labels: true, label: 'a board with numbered dots' });
  const written = h('p', { class: 'written' });
  const form = h('div', { class: 'form' });
  const status = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });

  el.append(
    choice(BOARDS, (value) => { make = value; reset('This is a different game, and its normal form differs.'); }, { label: 'board' }),
    h('div', { class: 'side-by-side' }, holder, form),
    written,
    h('div', { class: 'controls' },
      button('Rename dots', rename),
      button('Turn', turn),
      button('Mirror', mirror),
      button('Redraw', redraw),
      h('span', { class: 'spacer' }),
      button('Reset', () => reset('Back to the first drawing.'))),
    status,
  );

  function load(board) {
    lines = engineLines(board);
    xy = Array.from(board.layout());
  }

  function labelsInPlay() {
    return [...new Set(lines.flat())].sort((a, b) => a - b);
  }

  function show(message) {
    const board = nim.Board.fromLines(lines, xy);
    view.setBoard(board);
    written.textContent = `Lines: ${engineLines(board).map((line) => `{${line.join(' ')}}`).join(' ')}`;
    const [part] = nim.normalForm(board);
    form.replaceChildren(
      h('p', { class: 'form-title' }, 'As the solver stores it: a row per line, a column per class of twins'),
      formTable(part),
      h('p', { class: 'form-title' }, 'Fingerprint'),
      h('code', { class: 'fingerprint' }, groupedHex(part.fingerprint)),
      h('p', { class: 'form-title' }, 'Nimber ', nimberBadge(nim.nimber(board))),
    );
    const same = part.fingerprint === lastPrint;
    lastPrint = part.fingerprint;
    status.textContent = message ?? (same ? 'Same fingerprint as before.' : 'The fingerprint changed.');
  }

  function reset(message) {
    load(make());
    lastPrint = undefined;
    show(message ?? '');
  }

  function rename() {
    const old = labelsInPlay();
    const fresh = shuffle(range(old.length));
    const to = new Map(old.map((label, i) => [label, fresh[i]]));
    const moved = new Array(2 * old.length).fill(NaN);
    for (const label of old) {
      moved[2 * to.get(label)] = xy[2 * label];
      moved[2 * to.get(label) + 1] = xy[2 * label + 1];
    }
    lines = shuffle(lines.map((line) => line.map((label) => to.get(label))));
    xy = moved;
    show();
  }

  function centre() {
    const labels = labelsInPlay();
    const mean = (k) => labels.reduce((sum, l) => sum + xy[2 * l + k], 0) / labels.length;
    return [mean(0), mean(1)];
  }

  function turn() {
    // A third of a full turn: a triangle lands on itself.
    const [cx, cy] = centre();
    const [cos, sin] = [Math.cos((2 * Math.PI) / 3), Math.sin((2 * Math.PI) / 3)];
    for (const l of labelsInPlay()) {
      const [x, y] = [xy[2 * l] - cx, xy[2 * l + 1] - cy];
      xy[2 * l] = cx + x * cos - y * sin;
      xy[2 * l + 1] = cy + x * sin + y * cos;
    }
    show();
  }

  function mirror() {
    const [cx] = centre();
    for (const l of labelsInPlay()) xy[2 * l] = 2 * cx - xy[2 * l];
    show();
  }

  function redraw() {
    // The dots on a circle, in a random order.
    const labels = shuffle(labelsInPlay());
    const radius = labels.length / 4;
    labels.forEach((l, i) => {
      const angle = (2 * Math.PI * i) / labels.length;
      xy[2 * l] = radius * Math.sin(angle);
      xy[2 * l + 1] = -radius * Math.cos(angle);
    });
    show();
  }

  reset('');
});

// ---------------------------------------------------------------------------
// Figure 2: twins merge into one class with a count.

figure('#fig-canon-twins [data-figure="twins"]', (el, nim) => {
  const SHAPES = [
    ['One line', (n) => nim.Board.heaps([n])],
    ['Two lines', (n) => {
      // An L: a row of n dots and a column of n dots sharing the corner.
      const row = range(n);
      const column = [0, ...range(n - 1).map((i) => n + i)];
      const xy = [...row.flatMap((i) => [i, n - 1]), ...range(n - 1).flatMap((i) => [0, n - 2 - i])];
      return nim.Board.fromLines([row, column], xy);
    }],
  ];
  let make = SHAPES[0][1];
  let n = 5;
  let merged = false;

  const holder = h('div', { class: 'board-holder' });
  const view = new BoardView(holder, { board: make(n), label: 'a board of twin dots' });
  const size = h('span', { class: 'size', 'aria-live': 'polite' });
  const fewer = button('−', () => resize(-1), { title: 'fewer dots' });
  const more = button('+', () => resize(1), { title: 'more dots' });
  const mergeButton = button('Merge twins', () => { merged = !merged; update(); });
  const facts = h('dl', { class: 'facts' });

  el.append(
    choice(SHAPES, (value) => { make = value; build(); }, { label: 'board' }),
    holder,
    h('div', { class: 'controls' }, fewer, size, more, h('span', { class: 'spacer' }), mergeButton),
    facts,
  );

  function resize(step) {
    n = Math.min(10, Math.max(2, n + step));
    build();
  }

  function build() {
    view.setBoard(make(n));
    update(true);
  }

  function update(instantly = false) {
    const board = view.board;
    const classes = nim.twinClasses(board);
    mergeButton.textContent = merged ? 'Split twins' : 'Merge twins';
    mergeButton.setAttribute('aria-pressed', String(merged));
    fewer.disabled = n <= 2;
    more.disabled = n >= 10;
    size.textContent = `${n} dots per line`;
    for (const twins of classes) {
      const labels = Array.from(twins.nodes);
      const points = labels.map((l) => view.at(l));
      const cx = points.reduce((s, [x]) => s + x, 0) / points.length;
      const cy = points.reduce((s, [, y]) => s + y, 0) / points.length;
      labels.forEach((label, i) => {
        const g = view.nodes.get(label);
        const [x, y] = view.at(label);
        g.classList.toggle('instant', instantly);
        g.style.transform = merged ? `translate(${cx}px, ${cy}px)` : `translate(${x}px, ${y}px)`;
        g.classList.toggle('merged', merged && labels.length > 1 && i === 0);
        g.classList.toggle('hidden-twin', merged && i > 0);
        g.querySelector('.count')?.remove();
        if (merged && i === 0 && labels.length > 1) {
          const count = svg('text', { class: 'count' });
          count.textContent = `×${labels.length}`;
          g.append(count);
        }
      });
    }
    const dots = board.nodes().length;
    facts.replaceChildren(
      h('dt', {}, 'Dots'), h('dd', {}, String(dots)),
      h('dt', {}, 'Twin classes'), h('dd', {}, String(classes.length)),
      h('dt', {}, 'Sets of dots a move could take'), h('dd', {}, nim.rawMoveCount(board).toLocaleString('en')),
      h('dt', {}, 'Moves the engine looks at'), h('dd', {}, String(board.moves().length)),
    );
  }

  build();
});

// ---------------------------------------------------------------------------
// Shared by the last two figures: a board whose dots and lines carry colours.

/** The engine's lines (in its own order) as arrays of labels. */
function drawingLines(drawing) {
  const sizes = Array.from(drawing.lineSizes);
  const flat = Array.from(drawing.lines);
  let at = 0;
  return sizes.map((n) => flat.slice(at, (at += n)));
}

/** Lower-case names for lines, so that the text can refer to them. */
const lineName = (i) => 'abcdefghijklmnopqrstuvwxyz'[i] ?? `#${i}`;

/** A count in words when it is small: "one line", "3 lines" → "three lines". */
function count(n, singular, plural = `${singular}s`) {
  const words = ['no', 'one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten'];
  return `${words[n] ?? n} ${n === 1 ? singular : plural}`;
}

const capital = (text) => text[0].toUpperCase() + text.slice(1);

/** A list of names in prose: "a", "a and b", "a, b and c". */
function listed(names) {
  if (names.length < 2) return names.join('');
  return `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`;
}

/** A small swatch for a colour: a dot colour shows its number, a line colour its letter. */
function chip(kind, colour) {
  const text = kind === 'dot' ? String(colour + 1) : LETTERS[colour % 26];
  return h('span', { class: `chip ${kind} ${paint(colour)}`, title: `${kind === 'dot' ? 'dot' : 'line'} colour ${text}` }, text);
}

/**
 * A BoardView with a tag past the end of every line, an overlay for marks
 * and arrows, and the engine's lines matched to the drawn tracks.
 */
class ColouredBoard {
  constructor(holder, label) {
    this.holder = holder;
    this.label = label;
    this.tags = svg('g', { class: 'tags' });
    this.overlay = svg('g', { class: 'overlay' });
    this.arrowLayer = svg('g', { class: 'arrows' });
  }

  load(board, drawing) {
    if (!this.view) this.view = new BoardView(this.holder, { board, labels: true, label: this.label });
    else this.view.setBoard(board);
    const view = this.view;
    view.group.prepend(this.overlay);
    view.group.append(this.arrowLayer, this.tags);
    if (view.el.dataset.padded !== view.key) {
      // Room for the tags past the ends of the lines (once per drawing).
      view.el.dataset.padded = view.key;
      const [x0, y0, w, h0] = view.el.getAttribute('viewBox').split(' ').map(Number);
      view.el.setAttribute('viewBox', `${x0 - 40} ${y0 - 40} ${w + 80} ${h0 + 80}`);
      view.el.style.maxWidth = `${(w + 80) * 1.5}px`;
    }
    this.drawing = drawing;
    this.classOf = Array.from(drawing.classOf);
    this.lines = drawingLines(drawing);
    this.trackOf = this.lines.map((line) => view.tracks.find((t) => t.line.length === line.length && t.line.every((l) => line.includes(l))));
    this.tagAt = this.lines.map((line) => this.#tagPlace(line));
  }

  /** Just past one end of the line, away from its middle. */
  #tagPlace(line) {
    const points = line.map((l) => this.view.at(l));
    const first = points[0];
    let far = first;
    for (const p of points) if (Math.hypot(p[0] - first[0], p[1] - first[1]) > Math.hypot(far[0] - first[0], far[1] - first[1])) far = p;
    // The end further right (or, on an upright line, the upper end) gets the tag.
    const firstWins = Math.abs(first[0] - far[0]) > 1 ? first[0] > far[0] : first[1] < far[1];
    const [end, other] = firstWins ? [first, far] : [far, first];
    const length = Math.hypot(end[0] - other[0], end[1] - other[1]) || 1;
    return [end[0] + ((end[0] - other[0]) / length) * 34, end[1] + ((end[1] - other[1]) / length) * 34];
  }

  /** Colours dots by class colour (showing its number) and lines by colour; `tagText(i)` labels line i. */
  paint(classColours, lineColours, tagText) {
    for (const [label, g] of this.view.nodes) {
      const c = this.classOf[label];
      for (let i = 0; i < PALETTE; i++) g.classList.remove(`c${i}`);
      if (c < 0) continue;
      g.classList.add(paint(classColours[c]));
      g.querySelector('.label').textContent = String(classColours[c] + 1);
    }
    for (const t of this.view.tracks) for (let i = 0; i < PALETTE; i++) t.live.classList.remove(`c${i}`);
    this.tags.replaceChildren();
    this.tagEls = this.lines.map((_, i) => {
      this.trackOf[i]?.live.classList.add(paint(lineColours[i]));
      const [x, y] = this.tagAt[i];
      const g = svg('g', { class: `tag-holder ${paint(lineColours[i])}`, 'data-line': i, transform: `translate(${x} ${y})` });
      const text = svg('text', { class: 'tag' });
      text.textContent = tagText(i);
      g.append(svg('circle', { class: 'tag-hit', r: 22 }), svg('circle', { class: 'tag-ring', r: 19 }), text);
      this.tags.append(g);
      return g;
    });
  }

  /** Adds class `name` to the tracks and tags of `lines` (and removes it from the others). */
  markLines(lines, name) {
    const set = new Set(lines);
    this.lines.forEach((_, i) => {
      this.trackOf[i]?.live.classList.toggle(name, set.has(i));
      this.tagEls?.[i]?.classList.toggle(name, set.has(i));
    });
  }

  /** The middle of line `i`. */
  middle(i) {
    const points = this.lines[i].map((l) => this.view.at(l));
    return [points.reduce((sum, [x]) => sum + x, 0) / points.length, points.reduce((sum, [, y]) => sum + y, 0) / points.length];
  }

  /** Arrows from the middle of line l to the middle of line gamma[l], for every line that moves. */
  arrows(gamma) {
    this.arrowLayer.replaceChildren();
    if (!gamma) return;
    gamma.forEach((to, from) => {
      if (to === from) return;
      const [ax, ay] = this.middle(from);
      const [bx, by] = this.middle(to);
      const length = Math.hypot(bx - ax, by - ay) || 1;
      const [ux, uy] = [(bx - ax) / length, (by - ay) / length];
      const [x0, y0, x1, y1] = [ax + ux * 6, ay + uy * 6, bx - ux * 10, by - uy * 10];
      // Bend to the left of the direction of travel, so that a swap draws two arcs.
      const [mx, my] = [(x0 + x1) / 2, (y0 + y1) / 2];
      const [nx, ny] = [-(y1 - y0) * 0.3, (x1 - x0) * 0.3];
      const d = `M${x0} ${y0}Q${mx + nx} ${my + ny} ${x1} ${y1}`;
      this.arrowLayer.append(
        svg('path', { class: 'arrow-casing', d }),
        svg('path', { class: 'arrow', d, 'marker-end': 'url(#canon-arrow-head)' }),
        svg('circle', { class: 'arrow-start', cx: ax, cy: ay, r: 6 }),
      );
    });
  }
}

/** One arrow head for the whole section. */
function arrowHead(view) {
  if (document.getElementById('canon-arrow-head')) return;
  const defs = svg('defs');
  const marker = svg('marker', { id: 'canon-arrow-head', viewBox: '0 0 10 10', refX: 8, refY: 5, markerWidth: 4, markerHeight: 4, orient: 'auto-start-reverse' });
  marker.append(svg('path', { d: 'M0 0L10 5L0 10z', class: 'arrow-head' }));
  defs.append(marker);
  view.el.prepend(defs);
}

/** A board of the section that is not a grid with ties left: a triangle of side 6 without ten dots. */
function unevenBoard(nim) {
  let board = nim.Board.triangle(6);
  for (const label of [0, 1, 2, 3, 4, 6, 10, 13, 14, 19]) board = board.play([label]);
  return cleaned(nim, board);
}

// ---------------------------------------------------------------------------
// Figure 3: colour refinement, and the rule behind every colour.

figure('#fig-canon-colours [data-figure="colours"]', (el, nim) => {
  const BOARDS = [
    ['Board A', () => triangleWithout(nim, [0, 6])],
    ['Whole triangle', () => nim.Board.triangle(4)],
  ];
  let info;
  let at = 0;
  let picked; // { kind: 'dot', index } or { kind: 'line', index }

  const holder = h('div', { class: 'board-holder' });
  const coloured = new ColouredBoard(holder, 'a board whose dots and lines are coloured; pick a dot or a line to see how it got its colour');
  const status = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });
  const back = button('◀ Back', () => go(at - 1));
  const next = button('Step ▶', () => go(at + 1), { primary: true });
  const why = h('div', { class: 'why', 'aria-live': 'polite' });

  el.append(
    choice(BOARDS, (value) => load(value()), { label: 'board' }),
    h('div', { class: 'side-by-side' }, holder, why),
    status,
    h('div', { class: 'controls' }, back, next, h('span', { class: 'spacer' }), button('Start over', () => go(0))),
  );

  function load(board) {
    const shown = cleaned(nim, board);
    info = nim.labelling(shown);
    coloured.load(shown, info.drawing);
    picked = undefined;
    listen();
    go(0);
  }

  // Picking: click or tap a dot or a tag; or Tab to the board, arrows to move, Enter to pick.
  let listening = false;
  let focusAt = 0;
  function pickables() {
    const view = coloured.view;
    const dots = [...view.nodes.keys()].filter((l) => coloured.classOf[l] >= 0).map((l) => ({ kind: 'dot', label: l, el: view.nodes.get(l) }));
    const lines = coloured.tagEls.map((g, i) => ({ kind: 'line', index: i, el: g }));
    return [...dots, ...lines];
  }
  function listen() {
    if (listening) return;
    listening = true;
    const svgEl = coloured.view.el;
    svgEl.addEventListener('click', (event) => {
      const tag = event.target.closest?.('.tag-holder');
      const node = event.target.closest?.('.node');
      if (tag) pick({ kind: 'line', index: Number(tag.dataset.line) });
      else if (node) pick({ kind: 'dot', label: Number(node.dataset.label) });
    });
    svgEl.addEventListener('keydown', (event) => {
      const all = pickables();
      const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[event.key];
      if (step) {
        event.preventDefault();
        focusAt = (focusAt + step + all.length) % all.length;
        roving();
        all[focusAt].el.focus();
      } else if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        const item = all[focusAt];
        pick(item.kind === 'dot' ? { kind: 'dot', label: item.label } : { kind: 'line', index: item.index });
      } else if (event.key === 'Escape') {
        pick(undefined);
      }
    });
  }
  function roving() {
    const all = pickables();
    focusAt = Math.min(focusAt, all.length - 1);
    all.forEach((item, i) => {
      item.el.setAttribute('tabindex', i === focusAt ? 0 : -1);
      item.el.setAttribute('role', 'button');
      const text = item.kind === 'dot' ? item.el.querySelector('.label').textContent : item.el.textContent;
      item.el.setAttribute('aria-label', `${item.kind}, colour ${text}`);
    });
  }

  function pick(item) {
    if (item?.kind === 'dot') item = { kind: 'dot', index: coloured.classOf[item.label] };
    picked = item;
    go(at);
  }

  function go(index) {
    const rounds = info.rounds.length;
    at = Math.max(0, Math.min(rounds - 1, index));
    const round = info.rounds[at];
    const lineColours = Array.from(round.lineColours);
    const classColours = Array.from(round.classColours);
    const m = lineColours.length;
    coloured.paint(classColours, lineColours, (i) => LETTERS[lineColours[i] % 26]);

    const cells = round.cells;
    const tied = lineColours.filter((c) => lineColours.filter((d) => d === c).length > 1).length;
    const twins = Array.from(info.drawing.classSizes).some((n) => n > 1);
    let text;
    if (at === 0) {
      text = `At the start each class of twins is coloured by how many dots it has and how many lines pass through it, and all lines have the same colour.${
        twins ? '' : ' No dot here has a twin, so only the number of lines counts.'}`;
    } else {
      text = at === 1
        ? 'Round 1: each line is recoloured from its old colour together with the colours of its dots. The dots keep their colours in this round, because all lines still look the same.'
        : `Round ${at}: each dot is recoloured from its old colour together with the colours its lines had, and then each line from its old colour together with the new colours of its dots.`;
      if (cells === m) text += ' Now every line has a colour of its own, so the colours number the lines and nothing is left to choose.';
      else if (at === rounds - 1) text += ` This round split nothing, so the colouring is stable. ${capital(count(tied, 'line'))} still share their colour with another line; the next figure shows how the engine breaks such ties.`;
      else text += ` The lines now fall into ${cells} colours.`;
    }
    status.textContent = text;
    back.disabled = at === 0;
    next.disabled = at === rounds - 1;
    explain(round, at === 0 ? undefined : info.rounds[at - 1]);
    roving();
  }

  /** The panel beside the board: how the picked dot or line got its colour. */
  function explain(round, before) {
    coloured.view.unmark('picked');
    coloured.view.unmark('same');
    coloured.view.unmark('split');
    coloured.markLines([], 'picked');
    coloured.markLines([], 'same');
    coloured.markLines([], 'split');
    if (!picked) {
      why.replaceChildren(h('p', { class: 'hint-text' }, 'Pick a dot or a line (its letter) to see how it got its colour in this step.'));
      return;
    }
    const isLine = picked.kind === 'line';
    const i = picked.index;
    const colours = Array.from(isLine ? round.lineColours : round.classColours);
    const kind = isLine ? 'line' : 'dot';
    const labelsOf = (c) => [...coloured.view.nodes.keys()].filter((l) => coloured.classOf[l] === c);
    const mark = (items, name) => (isLine ? coloured.markLines(items, name) : coloured.view.mark(items.flatMap(labelsOf), name));
    mark([i], 'picked');
    const sizes = Array.from(info.drawing.classSizes);
    const degrees = Array.from(info.drawing.classLines);
    const title = isLine ? 'This line' : (sizes[i] > 1 ? `This class of ${sizes[i]} twin dots` : 'This dot');
    const parts = [h('p', { class: 'why-title' }, title, ' has colour ', chip(kind, colours[i]), '.')];

    const recipes = isLine ? round.lineRecipes : round.classRecipes;
    if (!before) {
      if (isLine) {
        parts.push(h('p', {}, 'At the start every line has the same colour.'));
      } else {
        const same = range(sizes.length).filter((c) => sizes[c] === sizes[i] && degrees[c] === degrees[i]);
        const others = same.length - 1;
        parts.push(h('p', {}, `It is a class of ${count(sizes[i], 'dot')} on ${count(degrees[i], 'line')}. `
          + `At the start a colour depends only on these two numbers${others ? `, and ${count(others, 'other class', 'other classes')} ${others === 1 ? 'has' : 'have'} the same two (marked with a dashed ring)` : ''}.`));
        mark(same.filter((c) => c !== i), 'same');
      }
    } else if (!recipes.length) {
      parts.push(h('p', {}, 'Dots keep their colour in the first round: every line still had the same colour, so its lines could not tell one dot from another.'));
    } else {
      const recipe = recipes[i];
      const withKind = isLine ? 'dot' : 'line';
      parts.push(
        h('div', { class: 'recipe', role: 'img', 'aria-label': `old colour and the colours combined with it, giving the new colour` },
          h('span', { class: 'recipe-part' }, h('span', { class: 'recipe-label' }, 'old'), chip(kind, recipe.old)),
          h('span', { class: 'recipe-op' }, '+'),
          h('span', { class: 'recipe-part' }, h('span', { class: 'recipe-label' }, isLine ? 'its dots, new' : 'its lines, before'), h('span', { class: 'chips' }, ...Array.from(recipe.with).map((c) => chip(withKind, c)))),
          h('span', { class: 'recipe-op' }, '→'),
          h('span', { class: 'recipe-part' }, h('span', { class: 'recipe-label' }, 'new'), chip(kind, colours[i]))),
      );
      const key = (r) => `${r.old}|${Array.from(r.with).join(',')}`;
      const sameOld = range(recipes.length).filter((j) => j !== i && recipes[j].old === recipe.old);
      const same = sameOld.filter((j) => key(recipes[j]) === key(recipe));
      const split = sameOld.filter((j) => key(recipes[j]) !== key(recipe));
      mark(same, 'same');
      mark(split, 'split');
      const things = isLine ? ['other line', 'other lines'] : ['other dot', 'other dots'];
      let text;
      if (!sameOld.length) text = `No ${things[0]} had the same old colour, so it already had a colour of its own and keeps one.`;
      else {
        text = `${capital(count(sameOld.length, ...things))} had the same old colour.`;
        if (same.length) {
          const who = same.length === sameOld.length ? (same.length === 1 ? 'It' : 'All of them') : capital(count(same.length, 'of them', 'of them'));
          text += ` ${who} ${same.length === 1 ? 'has' : 'have'} the same combination and so the same new colour as this one (marked with a dashed ring).`;
        }
        if (split.length) {
          const who = split.length === sameOld.length ? (split.length === 1 ? 'It' : 'All of them') : capital(count(split.length, 'of them', 'of them'));
          text += ` ${who} ${split.length === 1 ? 'has' : 'have'} a different combination and so ${split.length === 1 ? 'gets' : 'get'} a different new colour (marked with a dotted ring). That is where the old colour splits.`;
        }
      }
      if (isLine && sizes.some((n) => n > 1)) text += ' A class of twins counts once, with its own colour.';
      parts.push(h('p', {}, text));
    }
    why.replaceChildren(...parts);
  }

  load(BOARDS[0][1]());
});

// ---------------------------------------------------------------------------
// Figure 4: break the ties by hand, and compare with the engine's own run.

figure('#fig-canon-choose [data-figure="choose"]', (el, nim) => {
  const BOARDS = [
    ['Whole triangle', () => nim.Board.triangle(4)],
    ['Uneven board', () => unevenBoard(nim)],
  ];
  let board;
  let path = [];
  let node;
  let reached = []; // { path, writeup, part, order }
  let run;
  let showing; // a symmetry drawn on the board: { gamma, text }

  const holder = h('div', { class: 'board-holder' });
  const coloured = new ColouredBoard(holder, 'a board; choose one of the marked tied lines');
  const status = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });
  const choices = h('div', { class: 'controls choices', role: 'group', 'aria-label': 'tied lines to choose from' });
  const back = button('◀ Back', () => { path = path.slice(0, -1); update(); });
  const restart = button('Start over', () => { path = []; update(); });
  const runButton = button("Engine's run", () => { runOpen = !runOpen; update(); });
  let runOpen = false;
  const endPanel = h('div', { class: 'end' });
  const list = h('ol', { class: 'numberings' });
  const listHolder = h('div', { class: 'reached' });
  const runPanel = h('div', { class: 'run' });

  el.append(
    choice(BOARDS, (make) => load(make()), { label: 'board' }),
    h('div', { class: 'side-by-side' }, holder, endPanel),
    status,
    choices,
    h('div', { class: 'controls' }, back, restart, h('span', { class: 'spacer' }), runButton),
    listHolder,
    runPanel,
  );

  function load(next) {
    board = cleaned(nim, next);
    path = [];
    reached = [];
    run = nim.engineRun(board);
    node = nim.chooseLines(board, []);
    coloured.load(board, node.drawing);
    arrowHead(coloured.view);
    if (!coloured.listening) {
      coloured.listening = true;
      coloured.view.el.addEventListener('click', (event) => {
        const tag = event.target.closest?.('.tag-holder, .pick-line');
        const track = coloured.trackOf.findIndex((t) => t?.live === event.target);
        const line = tag ? Number(tag.dataset.line) : track;
        if (line >= 0 && Array.from(node.branch).includes(line)) choose(line);
      });
    }
    update();
  }

  function choose(line) {
    path = [...path, line];
    update();
  }

  const names = (lines) => listed(Array.from(lines).map(lineName));
  const pathText = (p) => (p.length ? Array.from(p).map(lineName).join(', then ') : 'nothing');

  function update() {
    node = nim.chooseLines(board, path);
    const level = node.levels.at(-1);
    const stable = level.stable;
    const lineColours = Array.from(stable.lineColours);
    const end = node.end;
    const order = end ? Array.from(end.order) : undefined;
    const branch = Array.from(node.branch);
    coloured.paint(Array.from(stable.classColours), lineColours, (i) => (end && !showing ? String(order.indexOf(i) + 1) : lineName(i)));
    coloured.markLines(branch, 'tied');
    coloured.markLines(path, 'chosen');
    coloured.arrows(showing?.gamma);

    // Wide invisible strokes over the lines one may choose, for fingers.
    coloured.overlay.querySelectorAll('.pick-line').forEach((p) => p.remove());
    for (const i of branch) {
      const points = coloured.lines[i].map((l) => coloured.view.at(l));
      coloured.overlay.append(svg('path', { class: 'pick-line', 'data-line': i, d: `M${points.map(([x, y]) => `${x} ${y}`).join('L')}` }));
    }

    choices.replaceChildren(...(branch.length
      ? [h('span', { class: 'choices-label' }, 'Choose'), ...branch.map((i) => button(`line ${lineName(i)}`, () => choose(i)))]
      : []));

    let text;
    const levels = node.levels;
    if (!path.length) {
      const tiedLines = lineColours.filter((c) => lineColours.filter((d) => d === c).length > 1).length;
      text = `This is the stable colouring: ${count(tiedLines, 'line')} still share their colour with another line. The engine branches on the smallest group of tied lines that cannot all be swapped with each other without changing the board: lines ${names(branch)}, marked with a dashed outline. Choose one of them to give it a colour of its own.`;
    } else {
      const last = path.at(-1);
      text = `Line ${lineName(last)} got a colour of its own, and refinement ran again for ${level.rounds} ${level.rounds === 1 ? 'round' : 'rounds'}.`;
      if (branch.length) text += ` Lines ${names(branch)} are still tied, and choosing one of them is the next step.`;
    }
    if (end) {
      const sizes = Array.from(end.tieSizes);
      const ties = Array.from(end.ties);
      if (!sizes.length) text += ' Every line now has a colour of its own, so the colours number the lines. The numbers on the board are that numbering.';
      else {
        let at = 0;
        const groups = sizes.map((n) => ties.slice(at, (at += n)).map(lineName));
        text += ` ${groups.map((g) => `Lines ${listed(g)} still share a colour`).join('; ')}, but they can be swapped without changing the board, so every order of them gives the same write-up. The engine stops here as well and keeps them in the order it holds them. The numbers on the board are the numbering.`;
      }
      if (!reached.some((r) => same(r.path, path))) reached.push({ path: [...path], writeup: end.writeup, part: end.part, order });
    }
    status.textContent = text;
    back.disabled = !path.length;
    restart.disabled = !path.length;

    showEnd(end, order);
    showList();
    showRun();
    showing = undefined;
  }

  function showEnd(end, order) {
    if (!end) {
      endPanel.replaceChildren(h('p', { class: 'hint-text' }, `Choices so far: ${pathText(path)}. A numbering, its write-up and its fingerprint appear here once no tie is left that matters.`));
      return;
    }
    endPanel.replaceChildren(
      h('p', { class: 'form-title' }, `Write-up of this numbering: line ${order.map(lineName).join(', ')} in that order, one row each; a column per class of twins`),
      formTable(end.part, { rowLabels: order.map(lineName) }),
      h('p', { class: 'form-title' }, 'Fingerprint'),
      h('code', { class: 'fingerprint' }, groupedHex(end.part.fingerprint)),
    );
  }

  function showList() {
    if (!reached.length) {
      listHolder.replaceChildren();
      return;
    }
    const smallest = reached.reduce((best, r) => (r.writeup < best ? r.writeup : best), reached[0].writeup);
    list.replaceChildren(...reached.map((r, k) => {
      const firstEqual = reached.findIndex((o) => o.writeup === r.writeup);
      const notes = [];
      if (r.writeup === smallest) notes.push(h('span', { class: 'badge smallest' }, '★ smallest so far'));
      if (firstEqual < k) notes.push(h('span', { class: 'badge equal' }, `= same write-up as #${firstEqual + 1}`));
      else if (r.writeup !== smallest) notes.push(h('span', { class: 'badge larger' }, 'larger'));
      const item = h('li', { class: same(r.path, path) ? 'current' : '' },
        h('p', { class: 'numbering-title' }, `#${k + 1}: chose ${pathText(r.path)}`),
        formTable(r.part, { rowLabels: r.order.map(lineName), small: true }),
        h('p', { class: 'notes' }, ...notes));
      const buttons = [button('Go there', () => { path = [...r.path]; update(); })];
      if (firstEqual < k) {
        buttons.push(button(`Symmetry from #${firstEqual + 1}`, () => {
          path = [...r.path];
          const gamma = symmetry(reached[firstEqual].order, r.order);
          showing = { gamma };
          update();
          showSymmetry(gamma, `Numbering #${firstEqual + 1} and numbering #${k + 1} give the same write-up. Each arrow leads from a line to the line that has its number in #${k + 1}, and this map of the lines keeps the board as it is:`);
        }));
      }
      item.append(h('div', { class: 'controls' }, ...buttons));
      return item;
    }));
    listHolder.replaceChildren(h('h4', {}, 'Numberings reached'), list);
  }

  /** Line order_a[i] goes to order_b[i]. */
  function symmetry(a, b) {
    const gamma = range(a.length);
    a.forEach((line, i) => { gamma[line] = b[i]; });
    return gamma;
  }

  function showSymmetry(gamma, intro) {
    coloured.paint(Array.from(node.levels.at(-1).stable.classColours), Array.from(node.levels.at(-1).stable.lineColours), lineName);
    coloured.markLines(path, 'chosen');
    coloured.arrows(gamma);
    const moves = gamma.map((to, from) => [from, to]).filter(([from, to]) => from !== to);
    const fixed = gamma.filter((to, from) => to === from).length;
    status.textContent = `${intro} ${moves.map(([from, to]) => `${lineName(from)} goes to ${lineName(to)}`).join(', ')}${
      fixed ? `, and the other ${fixed} ${fixed === 1 ? 'line stays' : 'lines stay'} where ${fixed === 1 ? 'it is' : 'they are'}` : ''}.`;
  }

  function showRun() {
    runButton.setAttribute('aria-pressed', String(runOpen));
    if (!runOpen) {
      runPanel.replaceChildren();
      return;
    }
    const events = run.events;
    const items = events.map((event) => {
      const p = Array.from(event.path);
      const sym = Array.from(event.symmetry);
      const buttons = [];
      let text;
      if (event.kind === 'numbering') {
        const verdict = {
          first: 'This is its first numbering, so it is the best so far.',
          better: 'Its write-up is smaller than the best so far, so it becomes the best.',
          worse: 'Its write-up is larger than the best so far, so the engine forgets it.',
          'like first': 'Its write-up equals that of the first numbering, so the map between the two is a symmetry of the board.',
          'like best': 'Its write-up equals that of the best so far, so the map between the two is a symmetry of the board.',
        }[event.verdict];
        text = `Reached a numbering by choosing ${pathText(p)}. ${verdict}`;
        const sizes = Array.from(event.skippedSizes);
        if (sizes.length) {
          const flat = Array.from(event.skipped);
          let at = 0;
          const skipped = sizes.map((n) => flat.slice(at, (at += n)));
          text += ` This symmetry takes the first path onto this one, so the rest of this branch repeats what was seen: the engine skips choosing ${skipped.map(pathText).join(', and choosing ')}.`;
        }
        buttons.push(button('Go there', () => { path = p; update(); }));
      } else if (event.kind === 'skip') {
        text = `${p.length ? `After choosing ${pathText(p)}, it` : 'At the start, it'} does not try line ${lineName(event.line)}: a symmetry found earlier keeps the choices so far in place and takes line ${lineName(event.line)} to line ${lineName(event.onto)}, which it has tried already.`;
      } else {
        const moved = sym.map((to, from) => [from, to]).filter(([a, b]) => a !== b).map(([a]) => lineName(a));
        text = `Lines ${listed(moved)} can be swapped without changing the board. That is a symmetry found without reaching a numbering.`;
      }
      if (sym.length) {
        buttons.push(button('Show symmetry', () => {
          if (event.kind === 'numbering') path = p;
          showing = { gamma: sym };
          update();
          showSymmetry(sym, {
            numbering: 'The symmetry this numbering shows maps the lines like this:',
            skip: 'The symmetry that let the engine skip this branch maps the lines like this:',
            swap: 'This swap maps the lines like this:',
          }[event.kind]);
        }));
      }
      return h('li', {}, h('p', {}, text), h('div', { class: 'controls' }, ...buttons));
    });
    const mine = reached.length ? reached.reduce((best, r) => (r.writeup < best ? r.writeup : best), reached[0].writeup) : undefined;
    const summary = `The whole tree has ${run.tree} numberings. The engine reached ${run.leaves} of them, in this order, and kept the smallest write-up, with fingerprint ${groupedHex(run.fingerprint)}.`
      + (mine === undefined ? '' : mine === run.writeup ? ' That is the smallest write-up in your list too.' : ' Your list does not have that write-up yet.');
    runPanel.replaceChildren(h('h4', {}, "The engine's run"), h('p', {}, summary), h('ol', { class: 'events' }, ...items));
  }

  load(BOARDS[0][1]());
});
