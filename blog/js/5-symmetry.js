// Section 5: mirror strategies. A copycat bot, a broken mirror, the solver's
// pairing search on a few boards, and that search one step at a time.

import { BoardView, button, choice, color, figure, h, nimberBadge, sleep } from './lib/index.js';

const SVG = 'http://www.w3.org/2000/svg';
const svg = (tag, attributes = {}) => {
  const el = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attributes)) el.setAttribute(key, value);
  return el;
};

// Colours for telling things apart, in the order the brief asks for.
const PALETTE = ['--pink', '--blue', '--orange', '--purple', '--teal', '--rock'];
const tint = (i) => color(PALETTE[i % PALETTE.length]);
const LETTERS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ';

/** Partner of every label, from `[a0, b0, a1, b1, …]`. */
function partnerMap(pairs) {
  const partner = new Map();
  for (let i = 0; i < pairs.length; i += 2) {
    partner.set(pairs[i], pairs[i + 1]);
    partner.set(pairs[i + 1], pairs[i]);
  }
  return partner;
}

/** A small text tag on every node in `tags` (label -> text), coloured rings where `rings` says. */
function decorate(view, tags, rings = new Map()) {
  for (const [label, g] of view.nodes) {
    g.querySelectorAll('.tag, .pair-ring, .self-ring').forEach((el) => el.remove());
    if (rings.has(label)) {
      const ring = svg('circle', { class: 'pair-ring', r: 23 });
      ring.style.stroke = rings.get(label);
      g.insertBefore(ring, g.querySelector('.dot'));
    }
    if (tags.has(label)) {
      const text = svg('text', { class: 'tag' });
      text.textContent = tags.get(label);
      g.append(text);
    }
  }
}

/** Faint dashed links between partners, under the dots. */
function drawLinks(view, pairs) {
  view.group.querySelectorAll('.partner-link').forEach((el) => el.remove());
  const first = view.group.querySelector('.node');
  for (let i = 0; i < pairs.length; i += 2) {
    const [ax, ay] = view.at(pairs[i]);
    const [bx, by] = view.at(pairs[i + 1]);
    const link = svg('path', { class: 'partner-link', d: `M${ax} ${ay}L${bx} ${by}` });
    view.group.insertBefore(link, first);
  }
}

/** Numbers and ring colours for a pairing: pair k gets number k + 1. */
function showPairs(view, pairs, { links = true } = {}) {
  const tags = new Map();
  const rings = new Map();
  for (let i = 0; i < pairs.length; i += 2) {
    const k = i / 2;
    for (const label of [pairs[i], pairs[i + 1]]) {
      tags.set(label, String(k + 1));
      rings.set(label, tint(k));
    }
  }
  decorate(view, tags, rings);
  if (links) drawLinks(view, pairs);
  else view.group.querySelectorAll('.partner-link').forEach((el) => el.remove());
  return tags;
}

const listOf = (labels) => labels.join(', ');

// ---------------------------------------------------------------------------
// Figure 1: play first against a copycat.

const COPYCAT_BOARDS = [
  ['Two heaps', (nim) => nim.Board.heaps([3, 3])],
  ['Grid 2×4', (nim) => nim.Board.rect(2, 4)],
  ['Grid 4×4', (nim) => nim.Board.rect(4, 4)],
];

figure('#fig-copycat [data-figure="copycat"]', (el, nim) => {
  let make = COPYCAT_BOARDS[0][1];
  let board;
  let partner;
  let numberOf;
  let round = 0;
  let busy = false;

  const holder = h('div');
  const status = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });
  const view = new BoardView(holder, { board: make(nim), interactive: true, label: 'board with partners' });
  const take = button('Take', () => playerMove(), { primary: true });
  const again = button('New game', () => newGame());
  el.append(
    choice(COPYCAT_BOARDS, (value) => { make = value; newGame(); }, { label: 'board' }),
    holder,
    status,
    h('div', { class: 'controls' }, take, h('span', { class: 'spacer' }), again),
  );

  view.onSelect = () => updateButtons();

  function say(text, mood = '') {
    status.textContent = text;
    status.className = `status ${mood}`;
  }

  function updateButtons() {
    take.disabled = busy || board.isOver() || !board.isMove(view.selection);
  }

  function newGame() {
    round += 1;
    busy = false;
    board = make(nim);
    const search = nim.findMirror(board);
    partner = partnerMap(search.pairs);
    view.unmark();
    view.setBoard(board);
    numberOf = showPairs(view, Array.from(search.pairs));
    view.setInteractive(true);
    updateButtons();
    say('It is your move. Pick dots on one line and press Take.');
  }

  async function playerMove() {
    const move = view.selection;
    if (busy || !board.isMove(move)) return;
    const thisRound = round;
    busy = true;
    view.clearSelection();
    view.setInteractive(false);
    board = board.play(move);
    view.setBoard(board);
    const answer = move.map((label) => partner.get(label)).sort((a, b) => a - b);
    say(`You took ${move.length === 1 ? 'dot' : 'dots'} ${listOf(move.map((l) => numberOf.get(l)))}. The bot takes the partners.`);
    await sleep(450);
    if (round !== thisRound) return;
    view.mark(answer, 'bot');
    await sleep(750);
    if (round !== thisRound) return;
    // The partners always form a move here: that is what the conditions promise.
    board = board.play(answer);
    view.unmark('bot');
    view.setBoard(board);
    busy = false;
    view.setInteractive(!board.isOver());
    updateButtons();
    if (board.isOver()) say('The bot took the last dot, as it does in every game on this board when it moves second and copies.', 'lose');
    else say('The board is symmetric again, and it is your move.');
  }

  newGame();
});

// ---------------------------------------------------------------------------
// Figure 2: a pairing that breaks the third condition.

const BROKEN_BOARDS = [
  ['Two dots', { make: (nim) => nim.Board.heaps([2]), pairs: [0, 1] }],
  // A half turn: row r, column c goes to row 1 − r, column 2 − c.
  ['Grid 2×3', { make: (nim) => nim.Board.rect(2, 3), pairs: [0, 5, 1, 4, 2, 3] }],
];

figure('#fig-broken [data-figure="broken"]', (el, nim) => {
  let chosen = BROKEN_BOARDS[0][1];
  let board;
  let partner;
  let numberOf;
  let lastBot = [];
  let round = 0;
  let busy = false;

  const holder = h('div');
  const checks = h('ul', { class: 'checks' });
  const status = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });
  const view = new BoardView(holder, { board: chosen.make(nim), interactive: true, label: 'board with a broken mirror' });
  const copy = button('Copy', () => copyMove(), { primary: true });
  const take = button('Take', () => playerMove(view.selection));
  const again = button('New game', () => newGame());
  el.append(
    choice(BROKEN_BOARDS, (value) => { chosen = value; newGame(); }, { label: 'board' }),
    holder,
    checks,
    status,
    h('div', { class: 'controls' }, copy, take, h('span', { class: 'spacer' }), again),
  );
  view.onSelect = () => updateButtons();

  function say(text, mood = '') {
    status.textContent = text;
    status.className = `status ${mood}`;
  }

  /** The mirror image of the bot's last move, if it can still be played. */
  function copyOf() {
    const image = lastBot.map((label) => partner.get(label)).sort((a, b) => a - b);
    return board.isMove(image) ? image : undefined;
  }

  function updateButtons() {
    const playing = !busy && !board.isOver();
    copy.disabled = !playing || lastBot.length === 0;
    take.disabled = !playing || !board.isMove(view.selection);
  }

  function showChecks() {
    const c = nim.checkMirror(board, chosen.pairs);
    const row = (ok, text) => h('li', { class: ok ? 'yes' : 'no' }, h('span', { class: 'mark', 'aria-hidden': 'true' }, ok ? '✓' : '✗'), ` ${text}`, h('span', { class: 'sr-only' }, ok ? ' (holds)' : ' (fails)'));
    checks.replaceChildren(
      row(c.pairsUp, 'every dot has a partner'),
      row(c.linesToLines, 'every line goes onto a line'),
      row(c.offOwnImage, 'no line meets its own image'),
    );
  }

  function newGame() {
    round += 1;
    busy = false;
    lastBot = [];
    board = chosen.make(nim);
    partner = partnerMap(chosen.pairs);
    view.unmark();
    view.setBoard(board);
    numberOf = showPairs(view, chosen.pairs, { links: false });
    // Rings on the dots of every line that goes onto itself.
    const selfish = [];
    for (let i = 0; i < board.lineCount(); i++) {
      const line = Array.from(board.line(i));
      if (line.some((label) => line.includes(partner.get(label)))) selfish.push(...line);
    }
    for (const label of new Set(selfish)) {
      const g = view.nodes.get(label);
      g.insertBefore(svg('circle', { class: 'self-ring', r: 31 }), g.querySelector('.pair-ring'));
    }
    showChecks();
    botMove();
  }

  async function botMove() {
    const thisRound = round;
    busy = true;
    view.setInteractive(false);
    updateButtons();
    say('The bot moves…');
    await sleep(500);
    if (round !== thisRound) return;
    const move = Array.from(nim.botMove(board));
    view.mark(move, 'bot');
    await sleep(650);
    if (round !== thisRound) return;
    view.unmark('bot');
    board = board.play(move);
    view.setBoard(board);
    lastBot = move;
    busy = false;
    view.setInteractive(!board.isOver());
    updateButtons();
    // A pair taken whole in one move: its copy went with it.
    const whole = move.filter((l) => partner.get(l) > l && move.includes(partner.get(l)));
    const took = `The bot took ${count(move.length, 'dot')}`;
    if (whole.length > 0) {
      const pair = numberOf.get(whole[0]);
      const both = move.length === 2 ? `The bot took both dots numbered ${pair}` : `${took}, among them both dots numbered ${pair}`;
      say(`${both}, which are a dot and its partner taken in one move, so there is nothing ${board.isOver() ? 'left at all' : 'left to copy'}.`, 'lose');
    } else if (!copyOf()) {
      say(`${took}. Their partners are not all on the board any more, so copying no longer works.`, 'lose');
    } else {
      say(`${took} (numbered ${listOf(move.map((l) => numberOf.get(l)))}). You can copy the move or pick one of your own.`);
    }
  }

  function copyMove() {
    const image = copyOf();
    if (!image) {
      say('Copying is not possible here, because the partners of the bot\'s dots are not all on the board any more. Pick a move of your own.', 'lose');
      return;
    }
    playerMove(image);
  }

  function playerMove(move) {
    if (busy || !board.isMove(move)) return;
    view.clearSelection();
    board = board.play(move);
    view.setBoard(board);
    if (board.isOver()) {
      say('You took the last dot. You win!', 'win');
      updateButtons();
      return;
    }
    botMove();
  }

  newGame();
});

// ---------------------------------------------------------------------------
// Figure 3: the solver's checks on a few boards.

/** A board from lines and an `[x, y]` per label. */
const custom = (nim, lines, points) => nim.Board.fromLines(lines, points.flat());

const HEXAGON = {
  lines: [[5, 0], [0, 4], [4, 2], [2, 3], [3, 1], [1, 5]],
  // Around the hexagon: 5, 0, 4, 2, 3, 1.
  points: (() => {
    const order = [5, 0, 4, 2, 3, 1];
    const points = [];
    order.forEach((label, k) => {
      const angle = (Math.PI / 3) * k - Math.PI / 2;
      points[label] = [1.25 * Math.cos(angle), 1.25 * Math.sin(angle)];
    });
    return points;
  })(),
};

const FINDER_BOARDS = [
  ['Grid 2×4', (nim) => nim.Board.rect(2, 4)],
  ['Hexagon', (nim) => custom(nim, HEXAGON.lines, HEXAGON.points)],
  ['Grid 3×3', (nim) => nim.Board.rect(3, 3)],
  ['Grid 2×3', (nim) => nim.Board.rect(2, 3)],
  ['Cross', (nim) => custom(nim, [[0, 1, 2], [2, 3, 4, 5]], [[0, 2], [1, 2], [2, 2], [2, 0], [2, 1], [2, 3]])],
  ['Triangle', (nim) => nim.Board.triangle(3)],
  ['Staircase', (nim) => custom(nim, [[0, 1, 2], [3, 4], [1, 3], [2, 4, 5]], [[0, 2], [1, 2], [2, 2], [1, 1], [2, 1], [2, 0]])],
  ['3×3 less a corner', (nim) => nim.Board.rect(3, 3).play([0])],
];

const PLURAL = { class: 'classes', try: 'tries' };
const count = (n, word) => `${n} ${n === 1 ? word : PLURAL[word] ?? `${word}s`}`;

/** How many classes (or lines) each colour has, as "a: 2, b: 1". */
function colourCounts(colours) {
  const counts = [];
  for (const c of colours) if (c >= 0) counts[c] = (counts[c] ?? 0) + 1;
  return counts;
}

figure('#fig-finder [data-figure="finder"]', (el, nim) => {
  const holder = h('div');
  const verdict = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });
  const detail = h('p', { class: 'detail' });
  const view = new BoardView(holder, { board: FINDER_BOARDS[0][1](nim), label: 'board' });
  el.append(choice(FINDER_BOARDS, (make) => show(make(nim)), { label: 'board' }), holder, verdict, detail);

  function show(board) {
    view.unmark();
    view.setBoard(board);
    for (const { live } of view.tracks) {
      live.removeAttribute('data-colour');
      live.style.stroke = '';
    }
    const search = nim.findMirror(board);
    const dots = board.nodes().length;
    const nimber = nim.nimber(board);
    const lines = Array.from(search.lineColours).filter((c) => c >= 0).length;
    const classOf = Array.from(search.classOf);
    const classColours = Array.from(search.classColours);
    const classes = classColours.length;

    if (search.found) {
      const pairs = Array.from(search.pairs);
      showPairs(view, pairs);
      const tries = search.steps.filter((_, i) => i % 3 === 0 && search.steps[i] === 0).length;
      verdict.textContent = 'The solver found a pairing. Dots with the same number are partners.';
      verdict.className = 'status win';
      detail.replaceChildren(`${count(dots, 'dot')}, ${count(lines, 'line')}, ${count(classes, 'class')} of twins. The search needed ${count(tries, 'try')}. The nimber is `, nimberBadge(nimber), ', as the claim says.');
      return;
    }

    // Colour classes on the dots, a letter per colour.
    const tags = new Map();
    const rings = new Map();
    for (const label of board.nodes()) {
      const colour = classColours[classOf[label]];
      tags.set(label, LETTERS[colour].toLowerCase());
      rings.set(label, tint(colour));
    }
    decorate(view, tags, rings);
    view.group.querySelectorAll('.partner-link').forEach((el) => el.remove());

    verdict.className = 'status lose';
    const why = {
      'odd-dots': () => `The board has ${count(dots, 'dot')}, so one of them would be left without a partner.`,
      'odd-lines': () => `The board has ${count(lines, 'line')}. A pairing maps the lines onto each other in pairs, so their number has to be even.`,
      'odd-classes': () => `The board has ${count(classes, 'class')} of twins. A pairing maps the classes onto each other in pairs, so their number has to be even.`,
      'odd-line-colour': () => {
        const counts = colourCounts(search.lineColours);
        // Lines get dashes per colour, so colour is not the only cue.
        view.tracks.forEach(({ live }, i) => {
          const colour = search.lineColours[i];
          if (colour < 0) return;
          live.setAttribute('data-colour', colour % 2);
          live.style.stroke = tint(colour);
        });
        return `The refinement splits the lines into ${counts.length} colours (solid and dashed), with ${counts.join(' and ')} lines. A line and its image share a colour, so each colour needs an even number of lines.`;
      },
      'odd-class-colour': () => {
        const counts = colourCounts(classColours);
        const odd = counts.findIndex((n) => n % 2 === 1);
        return `Colour ${LETTERS[odd].toLowerCase()} has ${count(counts[odd], 'class')} of twins. Partners share a colour, so each colour needs an even number of classes.`;
      },
      'not-found': () => {
        const tries = search.steps.filter((_, i) => i % 3 === 0 && search.steps[i] === 0).length;
        return `Every count and every colour is even, but the search tried ${count(tries, 'pair')} without finding a pairing that works.`;
      },
      'gave-up': () => 'The search used up its budget.',
    }[search.reason];
    verdict.textContent = 'This board has no pairing.';
    detail.replaceChildren(why(), ' The nimber is ', nimberBadge(nimber), '.');
  }

  show(FINDER_BOARDS[0][1](nim));
});

// ---------------------------------------------------------------------------
// Figure 4: the search on a hexagon, step by step.

figure('#fig-steps [data-figure="steps"]', (el, nim) => {
  const board = custom(nim, HEXAGON.lines, HEXAGON.points);
  const search = nim.findMirror(board);
  const classOf = Array.from(search.classOf);
  // Every dot of the hexagon is a class of its own.
  const labelOf = [];
  board.nodes().forEach((label) => { labelOf[classOf[label]] = label; });
  const name = (cls) => LETTERS[cls];
  const steps = [];
  for (let i = 0; i < search.steps.length; i += 3) steps.push(search.steps.slice(i, i + 3));
  const lines = [];
  for (let i = 0; i < board.lineCount(); i++) lines.push(Array.from(board.line(i)));
  const isLine = (dots) => lines.some((line) => line.length === dots.length && dots.every((d) => line.includes(d)));

  const holder = h('div');
  const view = new BoardView(holder, { board, label: 'hexagon' });
  const status = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });
  const log = h('ol', { class: 'steps-log' });
  const back = button('Back', () => go(at - 1));
  const next = button('Step', () => go(at + 1), { primary: true });
  const run = button('Play', () => play());
  const reset = button('Reset', () => go(0));
  el.append(holder, status, h('div', { class: 'controls' }, back, next, run, h('span', { class: 'spacer' }), reset), log);

  let at = 0;
  let playing = 0;

  /** Why the pair `a`–`b` (classes) clashes, given the partners so far. */
  function clashReason(map) {
    for (const line of lines) {
      const image = line.map((label) => map.get(label));
      if (image.some((x) => x === undefined)) continue;
      if (!isLine(image)) {
        const words = (dots) => dots.map((l) => name(classOf[l])).join('–');
        return `the line ${words(line)} would go onto ${words(image)}, which is not a line`;
      }
    }
    return 'a line would not go onto a line';
  }

  function go(to) {
    at = Math.max(0, Math.min(steps.length, to));
    // Replay the first `at` steps.
    const map = new Map(); // label -> partner label
    const entries = [];
    let last;
    for (const [kind, a, b] of steps.slice(0, at)) {
      const [la, lb] = [labelOf[a], labelOf[b]];
      if (kind === 0) {
        map.set(la, lb);
        map.set(lb, la);
        entries.push([`${name(a)} ↔ ${name(b)}: try`, 'try']);
      } else {
        const reason = kind === 1 ? clashReason(map) : 'nothing works after it';
        map.delete(la);
        map.delete(lb);
        entries.push([kind === 1 ? `${name(a)} ↔ ${name(b)}: no, ${reason}` : `${name(a)} ↔ ${name(b)}: undo, ${reason}`, kind === 1 ? 'clash' : 'undo']);
      }
      last = [kind, la, lb];
    }
    const done = at === steps.length;
    const pairs = [];
    for (const [x, y] of map) if (x < y) pairs.push(x, y);
    // Partners in matching colours; every dot keeps its letter.
    const tags = new Map(Array.from(board.nodes(), (label) => [label, name(classOf[label])]));
    const rings = new Map();
    pairs.forEach((label, i) => rings.set(label, tint(Math.floor(i / 2))));
    decorate(view, tags, rings);
    drawLinks(view, pairs);
    view.unmark();
    if (last && !done) view.mark([last[1], last[2]], last[0] === 0 ? 'trying' : 'bot');
    log.replaceChildren(...entries.map(([text, kind]) => h('li', { class: kind }, text)));
    if (at === 0) {
      // The classes the search skips before its first try: they share a line with A.
      const [, , first] = steps[0];
      const skipped = [];
      for (let c = 1; c < first; c++) skipped.push(name(c));
      status.textContent = `The search takes ${count(steps.length, 'step')} and starts with A. ${skipped.join(' and ')} ${skipped.length === 1 ? 'shares' : 'share'} a line with A, so the first partner it tries is ${name(first)}.`;
    } else if (done) {
      status.textContent = `The search is done. It found ${pairs.length / 2} pairs, and every line is mapped onto the line opposite, so the nimber is `;
      status.append(nimberBadge(nim.nimber(board)), '.');
    } else {
      status.textContent = entries[entries.length - 1][0] + '.';
    }
    status.className = `status${done ? ' win' : ''}`;
    back.disabled = at === 0;
    next.disabled = done;
    run.disabled = done;
  }

  async function play() {
    const token = ++playing;
    while (at < steps.length && token === playing) {
      go(at + 1);
      await sleep(700);
    }
  }
  // Any manual step stops the playback.
  for (const b of [back, next, reset]) b.addEventListener('click', () => { playing += 1; });

  go(0);
});
