// Section 2: impartial games and the addition rule.
//
// Five figures: win/lose labels worked out backwards on the 2×2 grid; a
// table of sums of winning pieces; the mex rule on a real board; a sum of two
// boards played against the bot; and the key step of the proof on two heaps.

import { BoardView, boardData, button, choice, figure, h, nimberBadge, nimberText, sleep } from './lib/index.js';

const SVG = 'http://www.w3.org/2000/svg';
const svg = (tag, attributes = {}, ...children) => {
  const el = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attributes)) el.setAttribute(key, value);
  el.append(...children);
  return el;
};

/** Binary digits of `n`, `width` of them. */
const bits = (n, width) => n.toString(2).padStart(width, '0').split('').map(Number);

/** How many binary columns the largest of `values` needs (at least one). */
const widthOf = (values) => Math.max(1, ...values.map((v) => v.toString(2).length));

/**
 * A table of numbers in binary columns:
 * rows = [{ label, value, className?, rule? }]; `rule` draws a line above the row.
 * `column` (counted from the right, 0 = ones) is highlighted.
 */
function binaryTable(rows, { width, column = -1, caption } = {}) {
  width ??= widthOf(rows.map((r) => r.value));
  const table = h('table', { class: 'binary' });
  if (caption) table.append(h('caption', { class: 'visually-hidden' }, caption));
  const head = h('tr', {}, h('th', { scope: 'col' }, ''), h('th', { scope: 'col', class: 'eq' }, ''));
  for (let k = width - 1; k >= 0; k--) {
    head.append(h('th', { scope: 'col', class: k === column ? 'deciding' : null }, String(2 ** k)));
  }
  table.append(h('thead', {}, head));
  const body = h('tbody');
  for (const row of rows) {
    const tr = h('tr', { class: [row.className, row.rule ? 'rule' : null].filter(Boolean).join(' ') || null });
    tr.append(h('th', { scope: 'row' }, row.label), h('td', { class: 'eq' }, row.value === null ? '' : `${row.value} =`));
    const digits = row.value === null ? Array(width).fill('') : bits(row.value, width);
    digits.forEach((digit, i) => {
      const k = width - 1 - i;
      tr.append(h('td', { class: [k === column ? 'deciding' : null, digit === 1 ? 'one' : null].filter(Boolean).join(' ') || null }, String(digit)));
    });
    body.append(tr);
  }
  table.append(body);
  return table;
}

/** Two or more fresh boards side by side as one board (labels shifted, gap between). */
function sideBySide(nim, boards, gap = 1.2) {
  const lines = [];
  const xy = [];
  let offset = 0;
  let x0 = 0;
  for (const board of boards) {
    const data = boardData(board);
    const xs = data.labels.map((l) => data.xy[2 * l]);
    const ys = data.labels.map((l) => data.xy[2 * l + 1]);
    const [minX, maxX, minY] = [Math.min(...xs), Math.max(...xs), Math.min(...ys)];
    const size = Math.max(...data.labels) + 1;
    for (let l = 0; l < size; l++) {
      xy[2 * (offset + l)] = x0 + (data.xy[2 * l] - minX || 0);
      xy[2 * (offset + l) + 1] = data.xy[2 * l + 1] - minY || 0;
    }
    for (const line of data.lines) lines.push(line.map((l) => l + offset));
    offset += size;
    x0 += maxX - minX + gap;
  }
  return nim.Board.fromLines(lines, xy.map((v) => v ?? 0));
}

/** A small static drawing of `board` (for tables and graphs): an SVG <g>, `unit` pixels between dots. */
function miniBoard(board, { unit = 22, r = 6.5 } = {}) {
  const { labels, live, lines, xy } = boardData(board);
  const at = (l) => [xy[2 * l] * unit, xy[2 * l + 1] * unit];
  const g = svg('g', { class: 'mini' });
  for (const line of lines) {
    const points = line.map(at);
    // Straight lines only: from one end to the other.
    const [ax, ay] = points[0];
    const t = points.map(([x, y]) => (x - ax) + (y - ay) * 1.0001);
    const first = points[t.indexOf(Math.min(...t))];
    const last = points[t.indexOf(Math.max(...t))];
    g.append(svg('line', { class: 'track', x1: first[0], y1: first[1], x2: last[0], y2: last[1] }));
    const left = line.filter((l) => live.has(l)).map(at);
    if (left.length > 1) {
      const lt = left.map(([x, y]) => (x - ax) + (y - ay) * 1.0001);
      const [p, q] = [left[lt.indexOf(Math.min(...lt))], left[lt.indexOf(Math.max(...lt))]];
      g.append(svg('line', { class: 'track live', x1: p[0], y1: p[1], x2: q[0], y2: q[1] }));
    }
  }
  for (const l of labels) {
    const [x, y] = at(l);
    g.append(svg('circle', { class: live.has(l) ? 'dot' : 'dot taken', cx: x, cy: y, r }));
  }
  const xs = labels.map((l) => at(l)[0]);
  const ys = labels.map((l) => at(l)[1]);
  g.box = { x: Math.min(...xs), y: Math.min(...ys), w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys) };
  return g;
}

/** A standalone <svg> around miniBoard, `size` pixels high at most. */
function miniSvg(board, label, options) {
  const g = miniBoard(board, options);
  const pad = 10;
  const { x, y, w, h: ht } = g.box;
  const el = svg('svg', {
    class: 'mini-board wobble',
    viewBox: `${x - pad} ${y - pad} ${w + 2 * pad} ${ht + 2 * pad}`,
    width: w + 2 * pad,
    height: ht + 2 * pad,
    role: 'img',
    'aria-label': label,
  }, g);
  return el;
}

// ---------------------------------------------------------------------------
// Figure 1: label the positions of the 2×2 grid backwards, from the empty board.

figure('#fig-theory-backwards [data-figure="backwards"]', (el, nim) => {
  const start = nim.Board.rect(2, 2);
  // The 2×2 grid's symmetries: label = column * 2 + row; swap rows, swap columns, transpose.
  const maps = [];
  for (const swapRows of [0, 1]) for (const swapCols of [0, 1]) for (const transpose of [0, 1]) {
    maps.push((l) => {
      let [r, c] = [l % 2, l >> 1];
      if (transpose) [r, c] = [c, r];
      return ((c ^ swapCols) << 1) | (r ^ swapRows);
    });
  }
  const mask = (labels) => labels.reduce((m, l) => m | (1 << l), 0);
  const key = (board) => {
    const left = Array.from(board.nodes());
    return Math.min(...maps.map((map) => mask(left.map(map))));
  };

  // Every position reachable, up to symmetry, with its moves (all subsets the engine accepts).
  const positions = new Map(); // key -> { board, next: Set(key) }
  const visit = (board) => {
    const k = key(board);
    if (positions.has(k)) return k;
    const entry = { board, next: new Set(), dots: board.nodes().length };
    positions.set(k, entry);
    const left = Array.from(board.nodes());
    for (let subset = 1; subset < 1 << left.length; subset++) {
      const take = left.filter((_, i) => subset >> i & 1);
      if (board.isMove(take)) entry.next.add(visit(board.play(take)));
    }
    return k;
  };
  const top = visit(start);
  // The engine's verdict for each, and the order to label them: fewest dots first.
  for (const entry of positions.values()) entry.losing = nim.isLosing(entry.board);
  const order = [...positions.keys()].sort((p, q) => positions.get(p).dots - positions.get(q).dots || p - q);

  // Layout: one row per number of dots, most at the top.
  const W = 300;
  const rowGap = 124;
  const byDots = new Map();
  for (const k of order) {
    const d = positions.get(k).dots;
    if (!byDots.has(d)) byDots.set(d, []);
    byDots.get(d).push(k);
  }
  const maxDots = positions.get(top).dots;
  for (const [d, keys] of byDots) {
    keys.forEach((k, i) => {
      const entry = positions.get(k);
      entry.x = keys.length === 1 ? W / 2 : 70 + (i * (W - 140)) / (keys.length - 1);
      entry.y = 44 + (maxDots - d) * rowGap;
    });
  }
  const H = 44 + maxDots * rowGap + 52;

  const drawing = svg('svg', { class: 'graph', viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-label': 'positions of the 2×2 grid, from four dots at the top to none at the bottom' });
  const edges = svg('g', { class: 'edges' });
  const nodes = svg('g', { class: 'positions' });
  drawing.append(
    svg('defs', {}, svg('marker', { id: 'theory-arrow', viewBox: '0 0 10 10', refX: 8, refY: 5, markerWidth: 5, markerHeight: 5, orient: 'auto-start-reverse' }, svg('path', { d: 'M0 0L10 5L0 10z', class: 'arrowhead' }))),
    edges,
    nodes,
  );

  const halfBox = 26;
  for (const [k, entry] of positions) {
    entry.edges = new Map();
    for (const n of entry.next) {
      const target = positions.get(n);
      const [x1, y1, x2, y2] = [entry.x, entry.y + halfBox + 32, target.x, target.y - halfBox - 8];
      // An arrow that skips a row and would pass close to a position on it goes
      // straight down beside it and comes in from the side.
      const between = [...positions.values()].some((p) => p.y > y1 && p.y < y2
        && Math.min(Math.abs(p.x - x2), Math.abs(p.x - (x1 + ((x2 - x1) * (p.y - y1)) / (y2 - y1)))) < 2 * halfBox);
      const side = x1 < x2 ? -1 : 1;
      const xe = x2 + side * (halfBox + 10);
      const d = between
        ? `M${x1} ${y1}L${x1} ${target.y - 20}Q${x1} ${target.y} ${x1 - side * 20} ${target.y}L${xe} ${target.y}`
        : `M${x1} ${y1}C${x1} ${(2 * y1 + y2) / 3} ${x2} ${(y1 + 2 * y2) / 3} ${x2} ${y2}`;
      const path = svg('path', { d, class: 'edge', 'marker-end': 'url(#theory-arrow)' });
      edges.append(path);
      entry.edges.set(n, path);
    }
    const mini = miniBoard(entry.board, { unit: 30, r: 8 });
    const { x, y, w, h: ht } = mini.box;
    mini.setAttribute('transform', `translate(${entry.x - x - w / 2} ${entry.y - y - ht / 2})`);
    const frame = svg('rect', { class: 'frame', x: entry.x - halfBox - 6, y: entry.y - halfBox - 6, width: 2 * halfBox + 12, height: 2 * halfBox + 12, rx: 6 });
    const tag = svg('text', { class: 'tag', x: entry.x, y: entry.y + halfBox + 22 }, '?');
    const group = svg('g', { class: 'position wobble' }, frame, mini, tag);
    nodes.append(group);
    Object.assign(entry, { group, tag });
  }

  const say = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });
  const next = button('Next step', () => step(), { primary: true });
  const all = button('Label all', () => { while (done < order.length) step(); finish(); });
  const reset = button('Start over', () => restart());
  el.append(
    h('div', { class: 'backwards' }, drawing, h('div', { class: 'explain' }, say, h('div', { class: 'controls' }, next, all, reset))),
  );

  const describe = (entry) => entry.dots === 0 ? 'the empty board'
    : entry.dots === 1 ? 'one dot'
      : entry.dots === 2 ? (entry.board.isMove(Array.from(entry.board.nodes())) ? 'two dots on a line' : 'two dots on no common line')
        : entry.dots === 3 ? 'three dots' : 'the full grid';

  let done = 0;
  function clearHighlights() {
    for (const entry of positions.values()) {
      entry.group.classList.remove('current');
      for (const path of entry.edges.values()) path.classList.remove('active', 'winning');
    }
  }

  function finish() {
    clearHighlights();
    say.className = 'status';
    say.textContent = 'Every position is labelled now. The full grid is a loss, so the player who starts loses against perfect play.';
  }

  function step() {
    clearHighlights();
    if (done >= order.length) return;
    const entry = positions.get(order[done]);
    done += 1;
    entry.group.classList.add('current');
    entry.group.classList.add(entry.losing ? 'lose' : 'win');
    entry.tag.textContent = entry.losing ? 'LOSE' : 'WIN';
    const targets = [...entry.next].map((n) => positions.get(n));
    for (const [n, path] of entry.edges) {
      path.classList.add('active');
      if (positions.get(n).losing) path.classList.add('winning');
    }
    const name = describe(entry);
    const Name = name[0].toUpperCase() + name.slice(1);
    let text;
    if (entry.dots === 0) text = `${Name}: no move at all. The player to move has lost: LOSE.`;
    else if (!entry.losing) {
      const to = targets.find((t) => t.losing);
      text = `${Name}: one move (green) leads to ${describe(to)}, a loss for the other player. So: WIN.`;
    } else {
      const list = targets.map(describe).join(' or ');
      text = `${Name}: every move leaves ${list}, ${targets.length === 1 ? 'a win' : targets.length === 2 ? 'both wins' : 'all wins'} for the other player. So: LOSE.`;
    }
    say.textContent = text;
    say.className = `status ${entry.losing ? 'lose' : 'win'}`;
    next.disabled = all.disabled = done >= order.length;
  }

  function restart() {
    done = 0;
    clearHighlights();
    for (const entry of positions.values()) {
      entry.group.classList.remove('win', 'lose');
      entry.tag.textContent = '?';
    }
    next.disabled = all.disabled = false;
    say.className = 'status';
    say.textContent = 'Nothing is labelled yet. Press Next step to start from the bottom.';
  }
  restart();
});

// ---------------------------------------------------------------------------
// Figure 2: sums of winning pieces, win or lose.

const PIECES = [
  ['a single dot', (nim) => nim.Board.heaps([1])],
  ['two dots on a line', (nim) => nim.Board.heaps([2])],
  ['three dots on a line', (nim) => nim.Board.heaps([3])],
  ['a corner of three dots', (nim) => nim.Board.fromLines([[0, 1], [1, 2]], [0, 0, 1, 0, 1, 1])],
  ['the 2×3 grid', (nim) => nim.Board.rect(2, 3)],
];

figure('#fig-theory-pairs [data-figure="pairs"]', (el, nim) => {
  const pieces = PIECES.map(([name, make]) => ({ name, board: make(nim) }));
  for (const piece of pieces) {
    if (nim.isLosing(piece.board)) throw new Error(`${piece.name} should be a win`);
  }
  const table = h('table', { class: 'pairs' });
  const head = h('tr', {}, h('td', {}));
  pieces.forEach((p) => head.append(h('th', { scope: 'col' }, miniSvg(p.board, p.name, { unit: 14, r: 4.5 }))));
  table.append(h('thead', {}, head));
  const body = h('tbody');
  const cells = [];
  pieces.forEach((a, i) => {
    const row = h('tr', {}, h('th', { scope: 'row' }, miniSvg(a.board, a.name, { unit: 14, r: 4.5 })));
    pieces.forEach((b, j) => {
      const sum = sideBySide(nim, [a.board, b.board]);
      const losing = nim.isLosing(sum);
      const cell = h('button', {
        type: 'button',
        class: `cell ${losing ? 'lose' : 'win'}`,
        'aria-pressed': 'false',
        'aria-label': `${a.name} plus ${b.name}: ${losing ? 'lose' : 'win'}`,
        onclick: () => pick(i, j),
      }, losing ? 'LOSE' : 'WIN');
      cells.push({ cell, i, j, sum, losing, a, b });
      row.append(h('td', {}, cell));
    });
    body.append(row);
  });
  table.append(body);

  const holder = h('div', { class: 'sum-view' });
  const view = new BoardView(holder, { board: cells[0].sum, label: 'the chosen pair' });
  const say = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });
  el.append(h('div', { class: 'pairs-layout' }, h('div', { class: 'scroll' }, table), h('div', {}, holder, say)));

  function pick(i, j) {
    const chosen = cells.find((c) => c.i === i && c.j === j);
    for (const c of cells) c.cell.setAttribute('aria-pressed', String(c === chosen));
    view.setBoard(chosen.sum);
    say.className = `status ${chosen.losing ? 'lose' : 'win'}`;
    const same = chosen.a === chosen.b;
    say.textContent = `${chosen.a.name[0].toUpperCase()}${chosen.a.name.slice(1)} plus ${same ? 'another one' : chosen.b.name}: ${
      chosen.losing ? 'a loss for the player to move.' : 'a win for the player to move.'}`;
  }
  pick(0, 0);
});

// ---------------------------------------------------------------------------
// Figure 3: the mex machine.

const MEX_BOARDS = [
  ['2×3 grid', (nim) => nim.Board.rect(2, 3)],
  ['Triangle', (nim) => nim.Board.triangle(3)],
  ['T', (nim) => nim.Board.fromLines([[0, 1, 2], [1, 3]], [0, 0, 1, 0, 2, 0, 1, 1])],
  ['Heap of 4', (nim) => nim.Board.heaps([4])],
];

figure('#fig-theory-mex [data-figure="mex"]', (el, nim) => {
  let make = MEX_BOARDS[0][1];
  let board = make(nim);
  let analysis;
  let shown; // the move whose dots are picked, if any
  const holder = h('div', { class: 'mex-board' });
  const view = new BoardView(holder, { board, interactive: true, label: 'board for the mex rule' });
  const slots = h('div', { class: 'slots', role: 'group', 'aria-label': 'nimbers the moves leave' });
  const say = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });
  const play = button('Play it', () => {
    if (!shown) return;
    board = board.play(shown.take);
    refresh();
  }, { primary: true });
  const back = button('Start over', () => { board = make(nim); refresh(); });
  el.append(
    choice(MEX_BOARDS, (value) => { make = value; board = make(nim); refresh(); }, { label: 'board' }),
    h('div', { class: 'mex-layout' }, holder, h('div', {}, slots, say)),
    h('div', { class: 'controls' }, play, back),
  );

  view.onSelect = (picked) => {
    const key = picked.join(',');
    const move = analysis.moves.find((m) => Array.from(m.take).join(',') === key);
    if (move) show(move, false);
    else if (board.isMove(picked)) {
      // A move of a class the analysis lists under another representative.
      show({ take: picked, nimber: nim.nimber(board.play(picked)) }, false);
    } else show(undefined, false);
  };

  function show(move, select = true) {
    shown = move;
    if (select) view.setSelection(move ? Array.from(move.take) : []);
    for (const slot of slots.querySelectorAll('.slot')) {
      slot.classList.toggle('shown', !!move && Number(slot.dataset.nimber) === move.nimber);
    }
    play.disabled = !move;
    explain();
  }

  function refresh() {
    analysis = nim.analyse(board);
    shown = undefined;
    view.unmark();
    view.setBoard(board);
    view.clearSelection();
    const byNimber = new Map();
    for (const move of analysis.moves) {
      if (!byNimber.has(move.nimber)) byNimber.set(move.nimber, []);
      byNimber.get(move.nimber).push(move);
    }
    const top = Math.max(analysis.nimber, ...analysis.moves.map((m) => m.nimber));
    slots.replaceChildren();
    for (let n = 0; n <= top; n++) {
      const moves = byNimber.get(n) ?? [];
      const missing = moves.length === 0;
      const isMex = n === analysis.nimber;
      let cycle = 0;
      const slot = h('button', {
        type: 'button',
        class: `slot${missing ? ' missing' : ''}${isMex ? ' mex' : ''}`,
        'data-nimber': n,
        disabled: missing,
        'aria-label': missing ? `${nimberText(n)}: no move${isMex ? ', the smallest missing, so the nimber' : ''}` : `${nimberText(n)}: ${moves.length} kinds of move, show one`,
        onclick: () => { show(moves[cycle % moves.length]); cycle += 1; },
      }, h('span', { class: 'value' }, nimberText(n)), h('span', { class: 'count' }, missing ? (isMex ? 'mex' : '–') : `×${moves.length}`));
      slots.append(slot);
    }
    play.disabled = true;
    explain();
  }

  function explain() {
    const n = analysis.nimber;
    if (board.isOver()) {
      say.textContent = 'With no dots left there are no moves, so the set is empty and the nimber is ∗0.';
      return;
    }
    const reached = [...new Set(analysis.moves.map((m) => m.nimber))].sort((p, q) => p - q);
    const above = reached.filter((m) => m > n);
    let text = `No move leaves ${nimberText(n)} and every smaller nimber occurs, so this board has nimber ${nimberText(n)}.`;
    if (above.length) text += ` It can also move to ${above.map(nimberText).join(', ')}, which ${n === 0 ? 'an empty heap' : `a heap of ${n}`} could not.`;
    if (shown) text = `This move leaves ${nimberText(shown.nimber)}. ` + text;
    say.textContent = text;
  }

  refresh();
});

// ---------------------------------------------------------------------------
// Figure 4: a sum of two boards against the bot, with the XOR of the pieces.

const SUMS = [
  ['Triangle + 2×3 grid', (nim) => [nim.Board.triangle(3), nim.Board.rect(2, 3)]],
  ['T + heap of 5', (nim) => [nim.Board.fromLines([[0, 1, 2], [1, 3]], [0, 0, 1, 0, 2, 0, 1, 1]), nim.Board.heaps([5])]],
  ['2×3 grid twice', (nim) => [nim.Board.rect(2, 3), nim.Board.rect(2, 3)]],
];
const PART_CLASSES = ['part-0', 'part-1', 'part-2', 'part-3', 'part-4', 'part-5'];
const LETTERS = 'ABCDEFGHIJKL';

figure('#fig-theory-sum [data-figure="sum"]', (el, nim) => {
  let make = SUMS[0][1];
  let board;
  let botTurn = false;
  let round = 0;
  const holder = h('div', { class: 'sum-board' });
  const view = new BoardView(holder, { board: sideBySide(nim, make(nim)), interactive: true, label: 'two pieces to play on' });
  const tableHolder = h('div', { class: 'sum-table' });
  const status = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });
  const take = button('Take', () => playerMove(), { primary: true });
  const clear = button('Clear', () => view.clearSelection());
  const again = button('New game', () => newGame());
  el.append(
    choice(SUMS, (value) => { make = value; newGame(); }, { label: 'pieces' }),
    h('div', { class: 'sum-layout' }, holder, tableHolder),
    status,
    h('div', { class: 'controls' }, take, clear, h('span', { class: 'spacer' }), again),
  );
  view.onSelect = () => updateButtons();

  function updateButtons() {
    const playing = !botTurn && !board.isOver();
    take.disabled = !playing || !board.isMove(view.selection);
    clear.disabled = !playing || view.selection.length === 0;
  }

  function say(text, mood = '') {
    status.textContent = text;
    status.className = `status ${mood}`;
  }

  function show(next) {
    board = next;
    view.unmark();
    view.setBoard(board);
    const parts = nim.parts(board);
    // Letters and colours per piece, drawn on the dots.
    for (const g of view.nodes.values()) g.querySelector('.part-letter')?.remove();
    parts.forEach((part, i) => {
      const labels = Array.from(part.nodes);
      view.mark(labels, PART_CLASSES[i % PART_CLASSES.length]);
      for (const label of labels) {
        const text = svg('text', { class: 'part-letter' });
        text.textContent = LETTERS[i];
        view.nodes.get(label).append(text);
      }
    });
    const total = parts.reduce((x, p) => x ^ p.nimber, 0);
    const whole = nim.nimberByDefinition(board);
    const rows = parts.map((p, i) => ({ label: h('span', { class: `piece ${PART_CLASSES[i % PART_CLASSES.length]}` }, LETTERS[i]), value: p.nimber }));
    rows.push({ label: '⊕', value: total, rule: true, className: 'total' });
    tableHolder.replaceChildren(
      parts.length ? binaryTable(rows, { caption: 'nimbers of the pieces in binary, and their XOR' }) : h('p', { class: 'muted' }, 'No pieces left.'),
      h('p', { class: `check ${whole === total ? 'ok' : 'bad'}` },
        'Whole board, from the mex rule: ', nimberBadge(whole), whole === total ? ' = XOR ✓' : ' ≠ XOR'),
    );
    updateButtons();
    return total;
  }

  function newGame() {
    round += 1;
    botTurn = false;
    view.setInteractive(true);
    const total = show(sideBySide(nim, make(nim)));
    say(total === 0
      ? 'The XOR is 0, so you are to move in a lost position, and every move you make will give the bot a way back to 0.'
      : 'It is your move. The XOR is not 0, so some move makes it 0.');
  }

  function playerMove() {
    if (botTurn || !board.isMove(view.selection)) return;
    const move = view.selection;
    view.clearSelection();
    show(board.play(move));
    if (board.isOver()) say('You took the last dot. You win!', 'win');
    else botMove();
  }

  async function botMove() {
    const thisRound = round;
    botTurn = true;
    view.setInteractive(false);
    updateButtons();
    say('The bot is thinking…');
    await sleep(350);
    if (round !== thisRound) return;
    const move = nim.botMove(board);
    view.mark(move, 'bot');
    await sleep(700);
    if (round !== thisRound) return;
    botTurn = false;
    view.setInteractive(true);
    const total = show(board.play(move));
    if (board.isOver()) say('The bot took the last dot and wins this round.', 'lose');
    else say(total === 0
      ? 'It is your move. The bot left the XOR at 0, and every move you can make changes it.'
      : 'It is your move. The XOR is not 0, so some move makes it 0.');
  }

  newGame();
});

// ---------------------------------------------------------------------------
// Figure 5: steps 4 to 6 of the proof, on two heaps.

figure('#fig-theory-proof [data-figure="proof"]', (el, nim) => {
  let a = 5;
  let b = 3;
  let c = 2;
  const stepper = (name, get, set) => {
    const value = h('span', { class: 'value', 'aria-live': 'polite' });
    const minus = button('−', () => { set(get() - 1); update(); }, { title: `smaller ${name}` });
    const plus = button('+', () => { set(get() + 1); update(); }, { title: `larger ${name}` });
    minus.setAttribute('aria-label', `smaller ${name}`);
    plus.setAttribute('aria-label', `larger ${name}`);
    return { el: h('div', { class: 'stepper' }, h('span', { class: 'name' }, name), minus, value, plus), value, minus, plus };
  };
  const sa = stepper('a', () => a, (v) => { a = v; });
  const sb = stepper('b', () => b, (v) => { b = v; });
  const targets = h('div', { class: 'controls targets', role: 'radiogroup', 'aria-label': 'target c' });
  const holder = h('div', { class: 'proof-board' });
  let view;
  const tableHolder = h('div', { class: 'proof-table' });
  const say = h('p', { class: 'explain-text', role: 'status', 'aria-live': 'polite' });
  el.append(
    h('div', { class: 'controls' }, sa.el, sb.el),
    h('div', { class: 'targets-row' }, h('span', { class: 'name' }, 'c'), targets),
    h('div', { class: 'proof-layout' }, h('div', {}, holder), tableHolder),
    say,
  );

  function update() {
    a = Math.min(7, Math.max(1, a));
    b = Math.min(7, Math.max(1, b));
    const x = a ^ b;
    if (c > x) c = Math.max(0, x - 1);
    for (const [s, v] of [[sa, a], [sb, b]]) {
      s.value.textContent = String(v);
      s.minus.disabled = v <= 1;
      s.plus.disabled = v >= 7;
    }
    targets.replaceChildren();
    for (let t = 0; t <= x; t++) {
      const el = h('button', { type: 'button', role: 'radio', 'aria-checked': String(t === c), class: t === x ? 'itself' : null }, t === x ? `${t} = a⊕b` : String(t));
      el.addEventListener('click', () => { c = t; update(); });
      targets.append(el);
    }

    const heaps = nim.Board.heaps([a, b]);
    if (!view) view = new BoardView(holder, { board: heaps, label: 'two heaps' });
    view.unmark();
    view.setBoard(heaps);
    const width = 3;
    const d = c ^ x;
    if (c === x) {
      tableHolder.replaceChildren(binaryTable([
        { label: 'a', value: a }, { label: 'b', value: b }, { label: 'a⊕b', value: x, rule: true, className: 'total' },
      ], { width }));
      say.textContent = `This is step 1 of the proof: no move leads to ${x}. A move in heap a changes a to some other number, and combining with b keeps the two results different. The same holds for a move in heap b.`;
      return;
    }
    const k = Math.floor(Math.log2(d));
    const inA = (a >> k) & 1;
    const [mover, value] = inA ? ['a', a] : ['b', b];
    const after = value ^ d;
    tableHolder.replaceChildren(binaryTable([
      { label: 'a', value: a, className: inA ? 'chosen' : null },
      { label: 'b', value: b, className: inA ? null : 'chosen' },
      { label: 'a⊕b', value: x, rule: true, className: 'total' },
      { label: 'c', value: c },
      { label: 'd', value: d, rule: true, className: 'diff' },
      { label: `${mover}⊕d`, value: after, rule: true, className: 'chosen' },
    ], { width, column: k, caption: 'the numbers of the proof in binary' }));
    // The move: shorten the chosen heap to `after` dots (heap a has labels 0..a-1, heap b a..a+b-1).
    const first = inA ? 0 : a;
    const takeLabels = [];
    for (let i = after; i < value; i++) takeLabels.push(first + i);
    view.mark(takeLabels, 'hint');
    const left = heaps.play(takeLabels);
    const check = nim.nimber(left);
    say.replaceChildren(
      `d = c ⊕ (a⊕b) = ${d}. Its highest 1 is in the ${2 ** k}s column, where a⊕b has a 1, so exactly one heap does: ${mover} = ${value}. `,
      `${mover} ⊕ d = ${after}, which is smaller than ${value}, so take ${value - after} ${value - after === 1 ? 'dot' : 'dots'} from heap ${mover} (the ${inA ? 'top' : 'bottom'} row). `,
      `The heaps are then ${inA ? `${after} and ${b}` : `${a} and ${after}`}, and the engine gives them nimber `,
      nimberBadge(check),
      check === c ? ` = c.` : ` ≠ c (this should not happen).`,
    );
  }
  update();
});
