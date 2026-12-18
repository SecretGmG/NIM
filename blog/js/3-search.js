// Section 3: the search. How much work each idea saves, a stepper through
// the solver's questions, and the bound at work.

import { BoardView, button, choice, figure, h, nimberBadge, nimberText } from './lib/index.js';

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

// ---- 3. The stepper ----

const STEPPER_BOARDS = [
  ['Grid 2×3', (nim) => nim.Board.rect(2, 3)],
  ['Small triangle', (nim) => nim.Board.triangle(3)],
  ['Grid 3×3', (nim) => nim.Board.rect(3, 3)],
];
const MODES = [['Find the nimber', false], ['Is it ∗0?', true]];

/** Piece names: A, B, …, Z, AA, … */
const pieceName = (i) => (i < 26 ? String.fromCharCode(65 + i) : pieceName(Math.floor(i / 26) - 1) + pieceName(i % 26));

/** Plain data from the engine's trace (read once). */
function readTrace(trace) {
  return {
    steps: trace.steps,
    searched: trace.searched,
    expanded: trace.expanded,
    pieces: trace.pieces.map((p) => ({ nodes: Array.from(p.nodes), dots: p.dots, nimber: p.nimber })),
    lines: trace.lines.map((l) => ({
      ask: l.ask, depth: l.depth, piece: l.piece, pieces: Array.from(l.pieces), heap: l.heap,
      target: l.target, answer: l.answer, how: l.how, learned: l.learned, candidate: l.candidate,
      opened: l.opened, closed: l.closed,
    })),
  };
}

/** The question of a line, as text with nimber badges. */
function question(line, trace) {
  const t = () => nimberBadge(line.target);
  const name = (i) => h('strong', { class: 'piece-name' }, pieceName(i));
  switch (line.ask) {
    case 'board':
      return line.target < 0 ? ['What is the nimber of the board?'] : ['Is the board ', t(), '?'];
    case 'value':
      return ['What is the nimber of ', name(line.piece), '?'];
    case 'is':
      return ['Is ', name(line.piece), ' ', t(), '?'];
    case 'reach':
      return ['Can a move from ', name(line.piece), ' reach ', t(), '?'];
    case 'move': {
      const parts = line.pieces.flatMap((p, i) => (i ? [' + ', name(p)] : [name(p)]));
      if (line.heap) parts.push(...(parts.length ? [' + '] : []), nimberBadge(line.heap));
      if (!parts.length) parts.push('nothing');
      return ['Move to ', ...parts, ': is that ', t(), '?'];
    }
  }
  return [];
}

/** The answer of a line, and why, once it is known. */
function answer(line, trace) {
  const yes = line.answer === 1;
  const word = (ok) => h('span', { class: ok ? 'yes' : 'no' }, ok ? 'yes' : 'no');
  const why = (...text) => h('span', { class: 'why' }, ...text);
  const piece = trace.pieces[line.piece];
  if (line.ask === 'board' && line.target < 0) return [nimberBadge(line.answer)];
  if (line.ask === 'value') {
    const reason = {
      heap: 'a single line', cache: 'known', mirror: 'mirror strategy', search: '',
    }[line.how];
    return [nimberBadge(line.answer), reason ? why(reason) : ''];
  }
  const reasons = {
    cache: 'known',
    bound: line.ask === 'is'
      ? `${piece?.dots} dots: at most ∗${piece?.dots}`
      : `a move leaves fewer than ${piece?.dots} dots`,
    mirror: line.ask === 'move' ? 'mirror strategy: ∗0' : 'mirror strategy',
    listed: line.ask === 'reach' ? 'a move to a solved piece does' : 'a move reaches it',
    ruled: 'ruled out as its nimber before',
    search: '',
  };
  let reason = reasons[line.how] ?? '';
  if (line.learned >= 0) {
    reason = (reason ? `${reason}; ` : '') + (line.candidate
      ? `only ∗${line.learned} is left`
      : `it is ∗${line.learned}`);
  }
  return [word(yes), reason ? why(reason) : ''];
}

figure('#fig-search-trace [data-figure="trace"]', (el, nim) => {
  const traces = new Map();
  let boardEntry = STEPPER_BOARDS[0];
  let zero = false;
  let board;
  let trace;
  let step = 0;
  let items = [];

  const drawings = h('div', { class: 'pieces' });
  const log = h('ol', { class: 'log', tabindex: 0, 'aria-label': 'questions asked so far' });
  const status = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });
  const back = button('Back', () => go(step - 1));
  const next = button('Step', () => go(step + 1), { primary: true });
  const skip = button('Skip to answer', () => {
    const line = current();
    if (line && line.closed > step) go(line.closed);
  }, { title: 'Jump to where the current question is answered' });
  const start = button('Start', () => go(0));
  const end = button('End', () => go(trace.steps - 1));

  el.append(
    choice(STEPPER_BOARDS.map((b) => [b[0], b]), (b) => { boardEntry = b; load(); }, { label: 'board' }),
    choice(MODES, (z) => { zero = z; load(); }, { label: 'question' }),
    h('div', { class: 'stepper' }, h('div', { class: 'log-box' }, log), drawings),
    status,
    h('div', { class: 'controls' }, start, back, next, skip, end),
  );

  log.addEventListener('keydown', (event) => {
    const moves = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 };
    if (moves[event.key]) {
      event.preventDefault();
      go(step + moves[event.key]);
    }
  });

  function load() {
    const key = `${boardEntry[0]}|${zero}`;
    board = boardEntry[1](nim);
    if (!traces.has(key)) traces.set(key, readTrace(nim.trace(board, zero)));
    trace = traces.get(key);
    log.replaceChildren();
    items = trace.lines.map((line) => {
      const li = h('li', { style: `--depth: ${line.depth}` }, h('span', { class: 'q' }, ...question(line, trace)), h('span', { class: 'a' }));
      li.hidden = true;
      log.append(li);
      return li;
    });
    lastPieces = '';
    go(0);
  }

  /** The line that opens or closes at the current step. */
  function current() {
    return trace.lines.find((l) => l.opened === step || l.closed === step);
  }

  let lastPieces = '';
  function go(to) {
    step = Math.max(0, Math.min(trace.steps - 1, to));
    const now = current();
    trace.lines.forEach((line, i) => {
      const li = items[i];
      li.hidden = line.opened > step;
      const done = line.closed <= step;
      li.classList.toggle('open', !done);
      li.classList.toggle('current', line === now);
      const a = li.querySelector('.a');
      if (done && !a.childElementCount) a.replaceChildren(...answer(line, trace));
      if (!done && a.childElementCount) a.replaceChildren();
    });
    // Keep the current line in view inside the log, without moving the page.
    const li = items[trace.lines.indexOf(now)];
    if (li) {
      const box = log.parentElement;
      const top = li.offsetTop - box.offsetTop;
      if (top < box.scrollTop || top + li.offsetHeight > box.scrollTop + box.clientHeight) {
        box.scrollTop = top - box.clientHeight / 3;
      }
    }
    drawPieces(now);
    back.disabled = start.disabled = step === 0;
    next.disabled = end.disabled = step === trace.steps - 1;
    skip.disabled = !now || now.closed <= step;
    const tail = step === trace.steps - 1
      ? ` The run is complete: ${trace.searched} questions needed a search, and ${trace.expanded} pieces had their moves listed.`
      : '';
    status.textContent = `Step ${step + 1} of ${trace.steps}.${tail}`;
  }

  function drawPieces(line) {
    let shown = [];
    if (line?.ask === 'move') shown = line.pieces;
    else if (line && line.piece >= 0) shown = [line.piece];
    const key = `${boardEntry[0]}|${shown.join(',')}|${line?.ask === 'board'}`;
    if (key === lastPieces) return;
    lastPieces = key;
    drawings.replaceChildren();
    if (!line || line.ask === 'board') {
      const box = h('div', { class: 'piece' });
      new BoardView(box, { board, boil: false, label: 'the whole board' });
      drawings.append(h('figure', {}, box, h('figcaption', {}, 'The board')));
      return;
    }
    for (const i of shown) {
      const piece = trace.pieces[i];
      const box = h('div', { class: 'piece' });
      new BoardView(box, { board: nim.keepOnly(board, piece.nodes), boil: false, label: `piece ${pieceName(i)}` });
      drawings.append(h('figure', {}, box, h('figcaption', {}, h('strong', { class: 'piece-name' }, pieceName(i)), `: ${piece.dots} dots`)));
    }
    if (!shown.length) drawings.append(h('p', { class: 'why' }, 'Only single lines are left, and the nimber of a line is its number of dots.'));
  }

  load();
});

// ---- 4. The bound at work ----

const BOUND_PIECES = [
  // An L of four dots on the 3×3 grid, and six dots of the 3×4 grid: the
  // solver settled both this way (see the trace tests in search.rs).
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
