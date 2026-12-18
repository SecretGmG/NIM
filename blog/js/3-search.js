// Section 3: the search. How much work each idea saves, the solver's own
// search step by step, and the bound at work.

import { BoardView, boardData, button, choice, figure, h, nimberBadge, nimberText } from './lib/index.js';

const fmt = (n) => Math.round(n).toLocaleString('en-US');

/** Bars for a few counts: [{ label, value, note? , accent? }]. `log` scales by digits. */
function bars(rows, { log = false } = {}) {
  const size = (v) => (log ? Math.log10(v + 1) : v);
  const top = Math.max(...rows.map((r) => size(r.value)), 1e-9);
  const list = h('dl', { class: 'bars' });
  for (const row of rows) {
    const width = (72 * size(row.value)) / top;
    list.append(
      h('dt', {}, row.label),
      h('dd', {},
        h('span', { class: `bar${row.accent ? ' accent' : ''}`, style: `width: ${Math.max(width, 0.6)}%` }),
        h('span', { class: 'value' }, fmt(row.value)),
        row.note ? h('span', { class: 'note' }, row.note) : ''),
    );
  }
  return list;
}

const BOARDS = [
  ['Grid 2×3', (nim) => nim.Board.rect(2, 3)],
  ['Grid 3×3', (nim) => nim.Board.rect(3, 3)],
  ['Triangle', (nim) => nim.Board.triangle(4)],
  ['Grid 3×4', (nim) => nim.Board.rect(3, 4)],
  ['Grid 4×4', (nim) => nim.Board.rect(4, 4)],
];

/** A board, its counts computed once. */
function boardPanel(el, nim, render) {
  const memo = new Map();
  const holder = h('div', { class: 'small-board' });
  const out = h('div', { class: 'counts', 'aria-live': 'polite' });
  let view;
  const show = ([name, make]) => {
    const board = make(nim);
    if (!view) view = new BoardView(holder, { board, label: name });
    else view.setBoard(board);
    if (!memo.has(name)) memo.set(name, render(board, name));
    out.replaceChildren(...memo.get(name));
  };
  el.append(
    choice(BOARDS.map((b) => [b[0], b]), show, { label: 'board' }),
    h('div', { class: 'panel' }, holder, out),
  );
  show(BOARDS[0]);
}

// ---- 1. Growth: the definition, positions, pieces ----

figure('#fig-search-growth [data-figure="growth"]', (el, nim) => {
  boardPanel(el, nim, (board) => {
    const naive = nim.naiveWork(board);
    const values = nim.valuesWork(board);
    return [
      bars([
        { label: 'Every play followed', value: naive.plays },
        { label: 'Each set of dots once', value: naive.positions },
        { label: 'Each piece once', value: values.expanded, accent: true },
      ], { log: true }),
      h('p', { class: 'status' }, `${board.nodes().length} dots, nimber `, nimberBadge(values.nimber)),
    ];
  });
});

// ---- 2. Questions against values ----

figure('#fig-search-questions [data-figure="questions"]', (el, nim) => {
  boardPanel(el, nim, (board, name) => {
    const values = nim.valuesWork(board);
    const full = nim.solverWork(board, false);
    const zero = nim.solverWork(board, true);
    const questions = (w) => `${fmt(w.searched)} question${w.searched === 1 ? '' : 's'} searched`;
    const rows = [
      { label: 'Every value', value: values.expanded },
      { label: 'Questions: the nimber', value: full.expanded, note: questions(full), accent: true },
      { label: 'One question: is it ∗0?', value: zero.expanded, note: questions(zero), accent: true },
    ];
    const extra = full.symmetric > 0 && full.expanded === 0
      ? ` A mirror strategy settles the ${name.replace('Grid ', '')} grid before any moves are listed.`
      : '';
    return [
      bars(rows),
      h('p', { class: 'status' }, 'Nimber ', nimberBadge(full.nimber), `.${extra}`),
    ];
  });
});

// ---- 3. The search, step by step ----
//
// The engine's own search runs with a watcher (nim.trace) and reports every
// step: questions about pieces, the moves tried for them, and the questions
// those moves lead to. The figure draws that as a tree that grows as the
// reader steps, with each piece drawn where it lies on the board.

const STEPPER_BOARDS = [
  ['Grid 2×3', (nim) => nim.Board.rect(2, 3)],
  ['Triangle', (nim) => nim.Board.triangle(3)],
  ['Grid 3×3', (nim) => nim.Board.rect(3, 3)],
];
const MODES = [['Find the nimber', false], ['Is it ∗0?', true]];

/** Plain data from the engine's trace (read once). */
function readTrace(trace) {
  const nodes = trace.nodes.map((n, i) => ({
    id: i,
    kind: n.kind,
    parent: n.parent,
    opened: n.opened,
    closed: n.closed,
    nodes: Array.from(n.nodes),
    piece: n.piece,
    target: n.target,
    answer: n.answer,
    how: n.how,
    nimber: n.nimber,
    candidate: n.candidate,
    listed: n.listed,
    listedAt: n.listed_at,
    kept: n.kept,
    take: Array.from(n.take),
    rest: restOf(n),
    children: [],
  }));
  for (const n of nodes) if (n.parent >= 0) nodes[n.parent].children.push(n);
  const result = {
    nodes,
    steps: trace.steps,
    nimber: trace.nimber,
    questions: trace.questions,
    searched: trace.searched,
    expanded: trace.expanded,
  };
  trace.free();
  return result;
}

/** The pieces a move leaves: [{ nodes, how, value }]. */
function restOf(n) {
  const all = Array.from(n.rest);
  const sizes = Array.from(n.rest_sizes);
  const how = n.rest_how;
  const value = Array.from(n.rest_value);
  let at = 0;
  return sizes.map((size, i) => {
    const nodes = all.slice(at, at + size);
    at += size;
    return { nodes, how: how[i], value: value[i] };
  });
}

const SVG_NS = 'http://www.w3.org/2000/svg';
const svgEl = (tag, attributes = {}) => {
  const el = document.createElementNS(SVG_NS, tag);
  for (const [key, value] of Object.entries(attributes)) el.setAttribute(key, value);
  return el;
};

/**
 * A piece as a small drawing of the board: its dots and the lines between
 * them, the rest of the board as faint specks, the dots a move takes in
 * yellow.
 */
function miniBoard(data, piece, take = [], label = '') {
  const inPiece = new Set(piece);
  const taken = new Set(take);
  // The units of the main boards, so that the wobble looks the same.
  const at = (l) => [data.xy[2 * l] * 64, data.xy[2 * l + 1] * 64];
  const xs = data.labels.map((l) => at(l)[0]);
  const ys = data.labels.map((l) => at(l)[1]);
  const pad = 20;
  const [x0, y0] = [Math.min(...xs) - pad, Math.min(...ys) - pad];
  const [w, hgt] = [Math.max(...xs) - x0 + pad, Math.max(...ys) - y0 + pad];
  const el = svgEl('svg', { class: 'mini', viewBox: `${x0} ${y0} ${w} ${hgt}`, role: 'img', 'aria-label': label });
  el.style.setProperty('--aspect', (w / hgt).toFixed(3));
  const g = svgEl('g', { class: 'wobble' });
  for (const line of data.lines) {
    const on = line.filter((l) => inPiece.has(l));
    if (on.length < 2) continue;
    g.append(svgEl('path', { class: 'track', d: segment(on.map(at)) }));
  }
  for (const l of data.labels) {
    const [x, y] = at(l);
    const cls = taken.has(l) ? 'dot taken' : inPiece.has(l) ? 'dot' : 'speck';
    g.append(svgEl('circle', { class: cls, cx: x, cy: y, r: cls === 'speck' ? 5 : cls === 'dot' ? 13 : 15 }));
  }
  el.append(g);
  return el;
}

/** A stroke through points that lie on one line, end to end. */
function segment(points) {
  const [ax, ay] = points[0];
  let [dx, dy] = [0, 0];
  for (const [x, y] of points) if (Math.hypot(x - ax, y - ay) > Math.hypot(dx, dy)) [dx, dy] = [x - ax, y - ay];
  const t = points.map(([x, y]) => (x - ax) * dx + (y - ay) * dy);
  const order = points.map((p, i) => [t[i], p]).sort((a, b) => a[0] - b[0]).map(([, p]) => p);
  return `M${order.map(([x, y]) => `${x} ${y}`).join('L')}`;
}

const dotsText = (n) => `${n} dot${n === 1 ? '' : 's'}`;
const tag = (text, meaning, title) => h('span', { class: `tag ${meaning}`, title }, text);
const yesNo = (yes) => h('span', { class: `answer ${yes ? 'yes' : 'no'}` }, yes ? 'yes' : 'no');

/** What a node asks, as elements for its row. */
function rowQuestion(node, data, trace) {
  const piece = miniBoard(data, node.nodes, [], `a piece of ${dotsText(node.nodes.length)}`);
  switch (node.kind) {
    case 'board': {
      const board = miniBoard(data, node.nodes, [], 'the whole board');
      return node.target < 0
        ? [h('span', { class: 'q' }, 'the board: what is g(', board, ')?')]
        : [h('span', { class: 'q' }, 'the board: is g(', board, ') = ', nimberBadge(0), '?')];
    }
    case 'question':
      return node.target < 0
        ? [h('span', { class: 'q' }, 'what is g(', piece, ')?')]
        : [h('span', { class: 'q' }, 'is g(', piece, ') = ', nimberBadge(node.target), '?')];
    case 'reach':
      return [h('span', { class: 'q' }, 'a move to ', nimberBadge(node.target), '?')];
    case 'move': {
      const drawing = miniBoard(data, node.nodes, node.take, `take ${dotsText(node.take.length)} from a piece of ${dotsText(node.nodes.length)}`);
      const beside = [];
      for (const p of node.rest) {
        if (p.how === 'heap') beside.push(['a line', p.value]);
        else if (p.how === 'cache') beside.push(['a solved piece', p.value]);
      }
      const note = [];
      beside.forEach(([what, value], i) => note.push(i ? ' and ' : 'beside ', `${what} `, nimberBadge(value)));
      if (node.rest.some((p) => p.how === 'pair')) note.push(note.length ? ' and ' : 'beside ', 'an equal pair');
      return [drawing, h('span', { class: 'q' }, 'leaves ', nimberBadge(node.target), '?'),
        note.length ? h('span', { class: 'beside' }, ...note) : ''];
    }
  }
  return [];
}

/** The answer of a node and how it was found, once it is answered. */
function rowAnswer(node) {
  const out = [];
  const isValue = node.target < 0;
  if (node.kind === 'board') {
    out.push(isValue ? nimberBadge(node.answer) : yesNo(node.answer === 1));
    return out;
  }
  if (node.kind === 'question') {
    out.push(isValue ? nimberBadge(node.answer) : yesNo(node.answer === 1));
    const meaning = isValue ? 'nimber' : node.answer === 1 ? 'yes' : 'no';
    const how = {
      heap: ['line', 'a single line: its nimber is its number of dots'],
      cache: ['cache', 'the nimber was in the cache'],
      excluded: ['cache', 'ruled out earlier, as the cache remembers'],
      bound: ['bound', 'more than the number of dots'],
      mirror: ['mirror', 'a mirror strategy: ∗0'],
      witness: ['witness', 'a move reaches the value'],
      exhausted: ['no move', 'no move reaches it, all smaller values are reached'],
      limit: ['bound', 'every smaller value is reached, and no more is possible'],
    }[node.how];
    if (how) out.push(tag(how[0], meaning, how[1]));
    if (!isValue && node.nimber >= 0 && node.answer === 0) {
      out.push(h('span', { class: 'learned' }, 'it is ', nimberBadge(node.nimber)));
      if (node.candidate) out.push(tag('only one left', 'nimber', 'the values ruled out and the bound leave one'));
    }
    return out;
  }
  if (node.kind === 'reach') {
    out.push(yesNo(node.answer === 1));
    if (node.how === 'known') out.push(tag('known', 'yes', 'a move to a position already solved'));
    if (node.how === 'excluded') out.push(tag('ruled out', 'yes', 'ruled out earlier, so some move reaches it'));
    if (node.how === 'bound') out.push(tag('bound', 'no', 'every move leaves fewer dots'));
    return out;
  }
  // A move.
  out.push(yesNo(node.answer === 1));
  if (node.answer === 1) out.push(tag('witness', 'yes', 'this move reaches the value'));
  if (node.how === 'mirror') out.push(tag('mirror', 'yes', 'it leaves a piece with a mirror strategy'));
  else if (node.how === 'cache') out.push(tag('cache', node.answer === 1 ? 'yes' : 'no', 'every piece it leaves was known'));
  return out;
}

/** A sentence on what happens at this step. */
function describe(node, closing) {
  const n = node.nodes.length;
  const t = node.target;
  if (node.kind === 'board') {
    if (!closing) {
      const what = t < 0 ? 'its nimber' : 'whether it is ∗0';
      return `The solver starts with an empty cache and asks for ${what}.`;
    }
    return t < 0 ? `The nimber of the board is ∗${node.answer}.` : `The board ${node.answer ? 'is' : 'is not'} ∗0.`;
  }
  if (node.kind === 'question') {
    if (!closing) {
      return t < 0
        ? `What is the nimber of this piece of ${dotsText(n)}? The move above needs its exact value.`
        : `Is the nimber of this piece of ${dotsText(n)} equal to ∗${t}? The answer decides whether the move above reaches its value.`;
    }
    const verdict = t < 0 ? `Its nimber is ∗${node.answer}.` : `The answer is ${node.answer ? 'yes' : 'no'}.`;
    switch (node.how) {
      case 'heap': return `A single line of ${dotsText(n)} is a heap, so its nimber is ∗${n}.`;
      case 'cache': return `The cache already holds the nimber of this piece, ∗${node.nimber}, so nothing is searched. ${verdict}`;
      case 'excluded': return `An earlier question showed that this piece is not ∗${t}, and the cache remembers it. The answer is no, without a search.`;
      case 'bound': return `The piece has only ${dotsText(n)}, so its nimber is at most ∗${n} and cannot be ∗${t}. The answer is no, without a search.`;
      case 'mirror': return `The second player can answer every move in this piece with a mirrored move, so its nimber is ∗0, and no move had to be listed.${t < 0 ? '' : ` ${verdict}`}`;
      case 'witness': {
        const extra = node.candidate
          ? ` The values ruled out so far and the bound of ${dotsText(n)} leave only ∗${node.nimber}, so that is its nimber.`
          : '';
        return `A move reaches ∗${t}, so the nimber of this piece is not ∗${t}. The answer is no.${extra}`;
      }
      case 'exhausted': {
        const smaller = node.nimber > 0 ? ', while every smaller value is reached' : '';
        return `No move reaches ∗${node.nimber}${smaller}, so the nimber is ∗${node.nimber}.${t < 0 ? '' : ` ${verdict}`}`;
      }
      case 'limit': return `Every value below ∗${node.nimber} is reached by some move, and no move can reach ∗${node.nimber} itself, so that is the nimber.${t < 0 ? '' : ` ${verdict}`}`;
    }
    return verdict;
  }
  if (node.kind === 'reach') {
    if (node.how === 'known') return `One of the moves leads to a position whose nimber is already known to be ∗${t}, so no search is needed for ∗${t}.`;
    if (node.how === 'excluded') return `An earlier question ruled out ∗${t} for this piece. Smaller values are checked first, so some move must reach ∗${t}.`;
    if (node.how === 'bound') return `No move can reach ∗${t}: every move takes a dot and leaves fewer than ${t}.`;
    if (!closing) return `Does some move from this piece reach ∗${t}? The moves are tried one at a time, those leaving the smallest pieces first.`;
    return node.answer ? `Yes, a move reaches ∗${t}, and the remaining moves are not tried.` : `None of the moves reaches ∗${t}.`;
  }
  // A move.
  const taken = `The move takes the ${node.take.length === 1 ? 'yellow dot' : `${node.take.length} yellow dots`}`;
  if (node.how === 'mirror') {
    const beside = node.rest.some((p) => p.how === 'heap' || p.how === 'cache') ? `, and the pieces beside it add up to ∗${t}` : '';
    return `${taken} and leaves a piece with a mirror strategy, whose nimber is ∗0${beside}. So it reaches ∗${t} without a search.`;
  }
  if (node.how === 'cache') {
    return `${taken}. Every piece it leaves has a known nimber, so it is clear at once that it ${node.answer ? 'reaches' : 'does not reach'} ∗${t}.`;
  }
  if (!closing) return `${taken}. Does the position it leaves have nimber ∗${t}? The smaller pieces are solved exactly, and the largest is asked the remaining question.`;
  return node.answer ? `This move reaches ∗${t}. It is a witness, so the other moves are not needed.` : `This move does not reach ∗${t}.`;
}

figure('#fig-search-trace [data-figure="trace"]', (el, nim) => {
  const traces = new Map();
  let boardEntry = STEPPER_BOARDS[0];
  let zero = false;
  let data;
  let trace;
  let step = 0;
  let rows = []; // per node: { li, row, answer, list, fold }
  const unfolded = new Set();

  const tree = h('ul', { class: 'tree', 'aria-label': 'the questions of the search' });
  const box = h('div', { class: 'tree-box', tabindex: 0, 'aria-label': 'the search so far; left and right arrow keys step' }, tree);
  const status = h('p', { class: 'step-text', role: 'status', 'aria-live': 'polite' });
  const counts = h('p', { class: 'counts' });
  const back = button('Back', () => go(step - 1));
  const next = button('Step', () => go(step + 1), { primary: true });
  const jump = button('To the answer', () => {
    const target = answerStep();
    if (target !== undefined) go(target);
  }, { title: 'Jump to the step where the current question is answered' });
  const start = button('Start', () => go(0));
  const end = button('End', () => go(trace.steps - 1));

  el.append(
    choice(STEPPER_BOARDS.map((b) => [b[0], b]), (b) => { boardEntry = b; load(); }, { label: 'board' }),
    choice(MODES, (z) => { zero = z; load(); }, { label: 'question' }),
    box,
    status,
    counts,
    h('div', { class: 'controls' }, start, back, next, jump, end),
  );

  box.addEventListener('keydown', (event) => {
    const moves = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 };
    if (moves[event.key] && event.target === box) {
      event.preventDefault();
      go(step + moves[event.key]);
    } else if (event.key === 'Home' || event.key === 'End') {
      event.preventDefault();
      go(event.key === 'Home' ? 0 : trace.steps - 1);
    }
  });

  function load() {
    const key = `${boardEntry[0]}|${zero}`;
    const board = boardEntry[1](nim);
    data = boardData(board);
    if (!traces.has(key)) traces.set(key, readTrace(nim.trace(board, zero)));
    trace = traces.get(key);
    unfolded.clear();
    tree.replaceChildren();
    rows = [];
    const build = (node, list) => {
      const answer = h('span', { class: 'a' });
      const fold = h('button', { type: 'button', class: 'fold', 'aria-expanded': 'true' }, '');
      fold.addEventListener('click', () => {
        if (unfolded.has(node.id)) unfolded.delete(node.id);
        else unfolded.add(node.id);
        go(step);
      });
      const row = h('div', { class: `row ${node.kind}` }, fold, ...rowQuestion(node, data, trace), answer);
      const children = h('ul', { class: node.kind === 'reach' ? 'flat' : null });
      const li = h('li', {}, row, children);
      list.append(li);
      rows[node.id] = { li, row, answer, children, fold, filled: false };
      for (const child of node.children) build(child, children);
    };
    build(trace.nodes[0], tree);
    go(0);
  }

  /** The node that opens or closes at the current step (the innermost). */
  function current() {
    let best;
    for (const node of trace.nodes) {
      if (node.opened === step || node.closed === step) best = node;
    }
    return best;
  }

  /** The step at which the innermost open question is answered. */
  function answerStep() {
    const now = current();
    let node = now;
    // A question that opens now is the one to answer; otherwise the
    // innermost question still open.
    if (!(node && node.opened === step && node.closed > step)) {
      node = undefined;
      for (const n of trace.nodes) if (n.opened <= step && step < n.closed) node = n;
    }
    while (node && node.kind !== 'question' && node.kind !== 'board' && node.closed <= step) node = trace.nodes[node.parent];
    return node && node.closed > step ? node.closed : undefined;
  }

  function go(to) {
    step = Math.max(0, Math.min(trace.steps - 1, to));
    const now = current();
    // A node answered at once is described by its answer.
    const closing = now && now.closed === step;
    for (const node of trace.nodes) {
      const r = rows[node.id];
      const visible = node.opened <= step;
      r.li.hidden = !visible;
      if (!visible) continue;
      const done = node.closed <= step;
      r.row.classList.toggle('done', done);
      r.row.classList.toggle('path', !done);
      r.row.classList.toggle('current', node === now);
      // Answer, with its meaning as a class for the row's accent.
      if (done && !r.filled) {
        r.answer.replaceChildren(...rowAnswer(node));
        r.filled = true;
      } else if (!done && r.filled) {
        r.answer.replaceChildren();
        r.filled = false;
      }
      r.row.dataset.meaning = done ? meaningOf(node) : '';
      // Finished branches are folded unless the reader opened them.
      const shown = node.children.filter((c) => c.opened <= step);
      // The current node shows its steps, and those of its children (so a
      // question just answered shows the moves that decided it); nodes
      // answered at once keep their single step (a witness) open.
      const near = now && (node === now || node.parent === now.id);
      const folded = done && !near && node.opened !== node.closed && !unfolded.has(node.id);
      r.children.hidden = folded;
      r.fold.hidden = !shown.length || !done || node.opened === node.closed;
      r.fold.setAttribute('aria-expanded', String(!folded));
      r.fold.setAttribute('aria-label', folded ? `show the ${shown.length} steps inside` : 'fold');
      r.fold.textContent = folded ? '+' : '−';
    }
    // Keep the current row in view inside the box, without moving the page.
    const r = now && rows[now.id];
    if (r) {
      const top = r.row.getBoundingClientRect().top - box.getBoundingClientRect().top + box.scrollTop;
      if (top < box.scrollTop + 8 || top + r.row.offsetHeight > box.scrollTop + box.clientHeight - 8) {
        box.scrollTo({ top: Math.max(0, top - box.clientHeight / 3), behavior: 'instant' });
      }
    }
    status.textContent = now ? describe(now, closing) : '';
    const asked = trace.nodes.filter((n) => n.kind === 'question' && n.opened <= step);
    const searched = asked.filter((n) => !INSTANT.includes(n.how));
    const listed = trace.nodes.filter((n) => n.listed && n.listedAt <= step).length;
    counts.replaceChildren(
      h('span', {}, h('strong', {}, String(asked.length)), ` question${asked.length === 1 ? '' : 's'} asked, `,
        h('strong', {}, String(searched.length)), ' of them searched'),
      h('span', {}, h('strong', {}, String(listed)), ` piece${listed === 1 ? '' : 's'} with ${listed === 1 ? 'its' : 'their'} moves listed`),
    );
    counts.dataset.searched = String(searched.length);
    counts.dataset.listed = String(listed);
    counts.dataset.questions = String(asked.length);
    back.disabled = start.disabled = step === 0;
    next.disabled = end.disabled = step === trace.steps - 1;
    jump.disabled = answerStep() === undefined;
  }

  load();
});

/** Answers that need no search: the engine does not count them as searched. */
const INSTANT = ['heap', 'cache', 'excluded', 'bound'];

/** The meaning of a finished node, for its colour: yes, no or nimber. */
function meaningOf(node) {
  if ((node.kind === 'question' || node.kind === 'board') && node.target < 0) return 'nimber';
  return node.answer === 1 ? 'yes' : 'no';
}

// ---- 4. The bound at work ----

const BOUND_PIECES = [
  // An L of four dots on the 3×3 grid, and six dots of the 3×4 grid: the
  // solver settled both this way (see blog/test/3-search.test.mjs).
  ['4 dots', (nim) => nim.keepOnly(nim.Board.rect(3, 3), [5, 6, 7, 8])],
  ['6 dots', (nim) => nim.keepOnly(nim.Board.rect(3, 4), [1, 5, 8, 9, 10, 11])],
];

figure('#fig-search-bound [data-figure="bound"]', (el, nim) => {
  let board;
  let dots;
  let witnesses; // one move per value below the bound
  let shown = 0;
  const holder = h('div', { class: 'small-board' });
  const tiles = h('ol', { class: 'tiles', 'aria-label': 'possible nimbers' });
  const status = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });
  const next = button('Next move', () => { shown += 1; update(); }, { primary: true });
  const again = button('Again', () => { shown = 0; update(); });
  let view;

  el.append(
    choice(BOUND_PIECES, (make) => load(make), { label: 'piece' }),
    h('div', { class: 'panel' }, holder, h('div', {}, tiles, status)),
    h('div', { class: 'controls' }, next, again),
  );

  function load(make) {
    board = make(nim);
    dots = board.nodes().length;
    const moves = nim.analyse(board).moves;
    // The smallest move reaching each value below the bound.
    witnesses = [];
    for (let value = 0; value < dots; value++) {
      const move = moves
        .filter((m) => m.nimber === value)
        .sort((a, b) => a.take.length - b.take.length)[0];
      witnesses.push(move && { take: Array.from(move.take), nimber: value });
    }
    if (!view) view = new BoardView(holder, { board, label: 'the piece' });
    else view.setBoard(board);
    shown = 0;
    update();
  }

  function update() {
    view.unmark();
    tiles.replaceChildren();
    for (let value = 0; value <= dots + 2; value++) {
      let state = 'open';
      let note = '';
      if (value > dots) [state, note] = ['bound', `above ${dots}`];
      else if (value < shown) [state, note] = ['reached', 'a move reaches it'];
      else if (value === dots && shown === dots) [state, note] = ['nimber', 'the nimber'];
      tiles.append(h('li', { class: state, title: note }, nimberText(value), h('span', { class: 'sr' }, `: ${note || 'not ruled out yet'}`)));
    }
    const last = witnesses[shown - 1];
    if (last) view.mark(last.take, 'selected');
    if (shown === 0) {
      status.textContent = `${dots} dots, so the nimber is at most ∗${dots}: anything above is out at once. Press Next move.`;
    } else if (shown < dots) {
      status.textContent = `Taking the yellow ${last.take.length === 1 ? 'dot' : 'dots'} leaves ∗${last.nimber}, so ∗${last.nimber} is not the nimber.`;
    } else {
      status.textContent = `∗0 to ∗${dots - 1} are ruled out and ∗${dots} is the bound: the nimber is ∗${dots}. No need to check the other moves.`;
    }
    next.disabled = shown >= dots;
    again.disabled = shown === 0;
  }

  load(BOUND_PIECES[0][1]);
});
