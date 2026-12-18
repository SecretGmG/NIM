// The play page: draw a board, play it, analyse it. This file wires the
// screen to the plain modules (session.js, model.js, codec.js) and to the
// solver in its worker (solver.js). Behaviour follows NIM Studio.

import { boardData, loadEngine } from '../lib/engine.js';
import { h, nimberBadge } from '../lib/ui.js';
import { decodeBoard, encodeBoard } from './codec.js';
import * as M from './model.js';
import { Session, bestHint } from './session.js';
import { Solver } from './solver.js';
import { PlayView } from './view.js';

const $ = (id) => document.getElementById(id);
const BOT_DELAY = 500; // ms the bot waits, so its move can be followed
const NOTICE_MS = 4000;
const FLASH_MS = 800;
const STORE = 'nim-play';
const PART_CLASSES = 6;

// ---------- state ----------

const session = new Session();
const view = new PlayView($('board'));
const solver = new Solver({ onUpdate: () => render() });
const ui = {
  tool: 'dot',
  focus: undefined, // the dot the keyboard is on
  hover: undefined, // a winning move the reader points at (dot ids)
  gesture: undefined, // what the current drag does
  noticeSerial: 0,
  flash: [],
  turnStarted: performance.now(),
  gameSeen: session.game,
  boardSeen: undefined,
};

// For the curious (and for testing in a browser console).
globalThis.nimPlay = { session, solver, view };

const store = {
  get(key) {
    try {
      return localStorage.getItem(`${STORE}:${key}`);
    } catch {
      return null;
    }
  },
  set(key, value) {
    try {
      localStorage.setItem(`${STORE}:${key}`, value);
    } catch {
      // Storage may be off (private windows); the page works without it.
    }
  },
};

// ---------- questions for the solver ----------

/** What the solver should answer for the current state, most important first. */
function questions() {
  const pos = session.position();
  const q = [];
  const add = (kind, p, extra) => q.push(Solver.question(kind, p, extra));
  if (session.isBotTurn()) add('bot', pos);
  if (session.isHinting()) {
    const prefer = M.toLabels(pos, session.selection.dots);
    const winning = session.analysis ? solver.answer(Solver.question('winning', pos))?.value : undefined;
    add('hint', pos, winning ? { prefer, candidates: winning } : { prefer });
  }
  if (session.revealKey === pos.key && !session.analysis) add('nimber', pos);
  if (session.analysis) {
    add('parts', pos);
    if (session.mode === 'play' && pos.lines.length > 0) add('winning', pos);
    const after = session.afterSelection();
    if (after) add('nimber', after);
  }
  return q;
}

// ---------- updating ----------

/** After any change of state: tell the solver what is wanted, then draw. */
function update() {
  if (session.game !== ui.gameSeen) {
    ui.gameSeen = session.game;
    ui.turnStarted = performance.now();
  }
  if (session.board !== ui.boardSeen) {
    ui.boardSeen = session.board;
    save();
  }
  if (ui.focus !== undefined && !session.isLive(ui.focus)) ui.focus = undefined;
  solver.want(questions());
}

function save() {
  const code = encodeBoard(session.board);
  store.set('board', code);
  const url = `${location.pathname}${location.search}#${code}`;
  if (location.hash.slice(1) !== code) history.replaceState(null, '', url);
  if (!$('link-field').hidden) $('link-field').value = location.href;
}

let renderQueued = false;
/** Draws everything; cheap enough to run on every change. */
function render() {
  if (renderQueued) return;
  renderQueued = true;
  requestAnimationFrame(() => {
    renderQueued = false;
    draw();
  });
}

function draw() {
  if (session.fitRequested) {
    session.fitRequested = false;
    fit();
  }
  const pos = session.position();
  const playing = session.mode === 'play';
  const notice = session.notice;
  if (notice && notice.serial !== ui.noticeSerial) {
    ui.noticeSerial = notice.serial;
    showNotice(notice);
  }

  // Analysis answers.
  const partsAnswer = session.analysis ? solver.answer(Solver.question('parts', pos)) : undefined;
  const parts = partsAnswer?.value;
  const winningAnswer = session.analysis && playing && pos.lines.length ? solver.answer(Solver.question('winning', pos)) : undefined;
  const hint = hintMove(pos);

  // The board.
  const marks = new Map();
  const letters = new Map();
  const mark = (ids, name) => {
    for (const id of ids) marks.set(id, [...(marks.get(id) ?? []), name]);
  };
  if (parts && parts.length > 1) {
    parts.forEach((part, i) => {
      const ids = M.toIds(pos, part.nodes);
      mark(ids, `part-${i % PART_CLASSES}`);
      for (const id of ids) letters.set(id, PlayView.letter(i));
    });
  }
  const last = session.lastMove();
  if (last) {
    const bot = session.isBot(last.player);
    mark(last.dots, bot ? 'last-bot' : `last-${session.opponent === 'bot' ? 0 : last.player}`);
    const letter = session.opponent === 'bot' ? (bot ? 'B' : 'Y') : String(last.player + 1);
    for (const id of last.dots) letters.set(id, letter);
  }
  if (hint?.dots) mark(hint.dots, 'hint');
  if (ui.hover) mark(ui.hover, 'preview');
  if (ui.flash.length) mark(ui.flash, 'flash');
  const scene = {
    board: session.board,
    mode: session.mode,
    live: (id) => session.isLive(id),
    selected: new Set(session.selection.dots),
    selectedLine: session.mode === 'draw' ? session.selection.line : null,
    rings: session.additions(),
    dim: playing && session.selection.dots.length > 0,
    marks,
    letters,
    focus: ui.focus,
    stroke: ui.gesture?.kind === 'stroke' ? { ids: ui.gesture.ids, cursor: ui.gesture.cursor } : undefined,
    marquee: ui.gesture?.kind === 'marquee' ? { a: ui.gesture.anchor, b: ui.gesture.cursor } : undefined,
  };
  view.render(scene);
  view.el.setAttribute('aria-label', boardLabel());

  // Mode, tools, buttons.
  for (const b of $('mode').querySelectorAll('button')) b.setAttribute('aria-checked', String(b.dataset.mode === session.mode));
  for (const b of $('tools').querySelectorAll('button')) b.setAttribute('aria-checked', String(b.dataset.tool === ui.tool));
  for (const b of $('opponent').querySelectorAll('button')) b.setAttribute('aria-checked', String(b.dataset.opponent === session.opponent));
  for (const b of $('bot-side').querySelectorAll('button')) b.setAttribute('aria-checked', String(Number(b.dataset.side) === session.botSide));
  $('draw-panel').hidden = playing;
  $('play-panel').hidden = !playing;
  $('bot-side').hidden = session.opponent !== 'bot';
  $('stage').dataset.playing = String(playing);
  $('stage').dataset.activeTool = ui.tool;
  $('tool-help').textContent = TOOL_HELP[ui.tool];
  const selected = session.selection;
  $('make-line').disabled = selected.dots.length < 2;
  $('delete').disabled = selected.dots.length === 0 && selected.line === null;
  $('draw-undo').disabled = !session.canUndo();
  $('draw-redo').disabled = !session.canRedo();
  $('play-undo').disabled = !session.canUndo();
  $('play-redo').disabled = !session.canRedo();
  $('clear-board').disabled = session.dotCount === 0;
  $('select-all').disabled = session.dotCount === 0;
  $('counts').textContent = countsText();
  $('take').disabled = !session.canSelect() || !session.isMove(selected.dots);
  $('clear-pick').disabled = selected.dots.length === 0;
  $('hint').disabled = !session.canSelect();
  $('hint').setAttribute('aria-pressed', String(session.isHinting()));
  $('reveal').setAttribute('aria-pressed', String(session.revealKey === pos.key));
  $('live').setAttribute('aria-pressed', String(session.analysis));
  $('analysis-quiet').hidden = session.analysis || session.revealKey === pos.key;

  // Status over the board.
  const status = $('stage-status');
  status.replaceChildren(...stageStatus(pos, parts));
  const won = session.winner();
  status.className = `stage-status${won !== undefined ? (session.isBot(won) ? ' lose' : ' win') : ''}`;
  $('turn').textContent = session.statusText();
  $('turn').className = `status turn${won !== undefined ? (session.isBot(won) ? ' lose' : ' win') : ''}`;
  $('hint-text').textContent = session.isHinting() ? hintText(hint) : '';
  const empty = $('stage-empty');
  empty.hidden = session.dotCount > 0;
  empty.textContent = playing
    ? 'There is nothing to play on yet. Switch to Draw and add some dots.'
    : 'Tap or click anywhere to add a dot, or load a preset.';

  // The solver.
  const thinking = solver.thinking;
  $('thinking').hidden = !thinking;
  if (thinking) $('thinking-text').textContent = `The solver is thinking (${(solver.elapsed / 1000).toFixed(1)} s).`;
  const botThinking = session.isBotTurn() && !solver.answer(Solver.question('bot', pos));
  $('move-now').hidden = !botThinking;
  if (botThinking && !thinking && solver.isStopped(Solver.question('bot', pos))) {
    $('thinking').hidden = false;
    $('thinking-text').textContent = 'You stopped the bot. Move now plays its smallest move.';
  }
  $('stop').hidden = !thinking;

  renderAnalysis(pos, partsAnswer, winningAnswer);
  scheduleBot(pos);
}

const TOOL_HELP = {
  dot: 'Tap empty space to add a dot. Tap a dot or a line to pick it; drag a dot to move it.',
  line: 'Drag from a dot across others to draw a line through them, or tap dots and press Make line.',
  move: 'Drag dots to move them, or drag across empty space to pick the dots inside a box.',
  erase: 'Tap a dot or a line to delete it.',
};

function countsText() {
  const n = session.dotCount;
  const lines = session.board.lines.length;
  const dots = `${n} ${n === 1 ? 'dot' : 'dots'} and ${lines} ${lines === 1 ? 'line' : 'lines'}`;
  if (n >= M.MAX_DOTS) return `${dots}. That is the most a board can have, because the solver numbers dots 0 to 127.`;
  return `${dots}. A board can have up to ${M.MAX_DOTS} dots.`;
}

function boardLabel() {
  const playing = session.mode === 'play';
  const live = session.board.dots.filter((d) => session.isLive(d.id)).length;
  return playing
    ? `game board, ${live} of ${session.dotCount} dots left, ${session.selection.dots.length} picked`
    : `drawing board, ${session.dotCount} dots and ${session.board.lines.length} lines`;
}

/** The status line over the board: whose turn, or who won, and the nimber when it is shown. */
function stageStatus(pos, parts) {
  const out = [];
  if (session.mode === 'play') {
    const won = session.winner();
    const player = won ?? session.toMove();
    if (session.dotCount > 0) out.push(playerChip(player), ' ');
    out.push(session.statusText());
  }
  if (session.showsNimber()) {
    const n = nimberOf(pos, parts);
    out.push(' ');
    if (n === undefined) out.push(h('span', { class: 'muted' }, 'Nimber: working it out.'));
    else out.push('Nimber ', nimberBadge(n), n === 0 ? ' (the player to move loses)' : ' (the player to move can win)');
  }
  return out;
}

function playerChip(player) {
  const bot = session.isBot(player);
  const cls = bot ? 'bot' : `p${session.opponent === 'bot' ? 0 : player}`;
  const text = session.opponent === 'bot' ? (bot ? 'B' : 'Y') : String(player + 1);
  return h('span', { class: `chip ${cls}`, 'aria-hidden': 'true' }, text);
}

/** The nimber of `pos` if known: from the pieces, or from a nimber question. */
function nimberOf(pos, parts) {
  if (parts) return parts.reduce((x, p) => x ^ p.nimber, 0);
  return solver.answer(Solver.question('nimber', pos))?.value;
}

/** The hint to show: { dots, extends } | { none: true } | { searching: true } | undefined. */
function hintMove(pos) {
  if (!session.isHinting()) return undefined;
  const q = questions().find((x) => x.message.kind === 'hint');
  const answer = q && solver.answer(q);
  if (!answer) return { searching: true, stopped: q && solver.isStopped(q) };
  if (answer.error) return { error: answer.error };
  if (answer.value.length === 0) return { none: true };
  const best = bestHint(answer.value.map((take) => M.toIds(pos, take)), session.selection.dots);
  return best;
}

function hintText(hint) {
  if (!hint) return '';
  if (hint.error) return `The solver failed: ${hint.error}`;
  if (hint.stopped) return 'You stopped the search for a winning move.';
  if (hint.searching) return 'Looking for a winning move.';
  if (hint.none) return 'There is no winning move here: every move loses against best play. Taking a single dot leaves the most room for a mistake.';
  if (session.selection.dots.length === 0) return 'The green dots are a winning move. Pick them and press Take.';
  return hint.extends
    ? 'The green dots are a winning move that includes the dots you picked.'
    : 'No winning move includes all of the dots you picked; the green dots are one that keeps as many of them as possible.';
}

// ---------- the analysis panel ----------

let stopNoted = false; // say "you stopped" once per panel

function renderAnalysis(pos, partsAnswer, winningAnswer) {
  stopNoted = false;
  const out = $('analysis-out');
  const blocks = [];
  const showing = session.showsNimber();
  if (showing) {
    const parts = partsAnswer?.value;
    const n = nimberOf(pos, parts);
    const q = Solver.question(session.analysis ? 'parts' : 'nimber', pos);
    const error = solver.answer(q)?.error;
    if (error) blocks.push(h('p', { class: 'error' }, `The solver failed: ${error}`));
    else if (n === undefined) blocks.push(pending(q, 'Working out the nimber of this position.'));
    else {
      blocks.push(h('p', { class: 'nimber-line' }, 'This position has nimber ', nimberBadge(n), '. ',
        pos.lines.length === 0
          ? 'No dots are left.'
          : n === 0
            ? 'Whoever is to move loses if the other player plays well.'
            : 'Whoever is to move can win by moving to a position with nimber ∗0.'));
    }
    if (session.analysis && parts) blocks.push(partsTable(pos, parts));
  }
  if (session.analysis && session.mode === 'play') {
    const after = session.afterSelection();
    if (session.selection.dots.length > 0) {
      if (!after) blocks.push(h('p', { class: 'selection-line' }, 'The picked dots do not lie on one line, so they are not a move yet.'));
      else {
        const q = Solver.question('nimber', after);
        const a = solver.answer(q);
        if (a?.value !== undefined) {
          blocks.push(h('p', { class: `selection-line${a.value === 0 ? ' good' : ''}` }, 'Taking the picked dots leaves ', nimberBadge(a.value),
            a.value === 0 ? ', so it is a winning move.' : ', so the other player could then win.'));
        } else blocks.push(pending(q, 'Working out what taking the picked dots leaves.'));
      }
    }
    if (pos.lines.length > 0) blocks.push(winningList(pos, winningAnswer));
  }
  out.replaceChildren(...blocks);
}

function pending(q, text) {
  if (solver.isStopped(q)) {
    if (stopNoted) return ''; // said once already
    stopNoted = true;
    return h('p', { class: 'muted' }, 'You stopped the solver, so the analysis of this position is not finished. ', h('button', { type: 'button', onclick: () => solver.resume() }, 'Go on'));
  }
  return h('p', { class: 'muted' }, text);
}

function partsTable(pos, parts) {
  if (parts.length === 0) return h('p', { class: 'muted' }, 'There are no pieces left.');
  if (parts.length === 1) {
    return h('p', { class: 'parts-one' }, 'The board is one piece: every dot is linked to every other through lines.');
  }
  const total = parts.reduce((x, p) => x ^ p.nimber, 0);
  const rows = parts.map((p, i) => h('tr', {},
    h('th', { scope: 'row' }, h('span', { class: `piece part-${i % PART_CLASSES}` }, PlayView.letter(i))),
    h('td', {}, `${p.nodes.length} ${p.nodes.length === 1 ? 'dot' : 'dots'}`),
    h('td', {}, nimberBadge(p.nimber)),
  ));
  rows.push(h('tr', { class: 'total' }, h('th', { scope: 'row' }, 'XOR'), h('td', {}), h('td', {}, nimberBadge(total))));
  return h('div', { class: 'parts' },
    h('p', {}, `The board falls into ${parts.length} pieces that share no line. The nimber of the whole board is the XOR of theirs.`),
    h('table', { class: 'parts-table' },
      h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, 'Piece'), h('th', { scope: 'col' }, 'Size'), h('th', { scope: 'col' }, 'Nimber'))),
      h('tbody', {}, ...rows)),
  );
}

function winningList(pos, answer) {
  const q = Solver.question('winning', pos);
  if (!answer) return pending(q, 'Looking for winning moves.');
  if (answer.error) return h('p', { class: 'error' }, `The solver failed: ${answer.error}`);
  const moves = answer.value;
  if (moves.length === 0) {
    return h('p', { class: 'winning-none' }, 'There is no winning move: every move leaves a position the other player can win.');
  }
  const list = h('ul', { class: 'winning-moves', 'aria-label': 'winning moves' });
  moves.slice(0, 60).forEach((take, i) => {
    const ids = M.toIds(pos, take);
    const preview = (on) => {
      ui.hover = on ? ids : undefined;
      render();
    };
    const b = h('button', {
      type: 'button',
      onmouseenter: () => preview(true),
      onmouseleave: () => preview(false),
      onfocus: () => preview(true),
      onblur: () => preview(false),
      onclick: () => {
        session.selectMove(ids);
        update();
      },
    }, `Move ${i + 1}: take ${ids.length} ${ids.length === 1 ? 'dot' : 'dots'}`);
    list.append(h('li', {}, b));
  });
  const note = moves.length > 60 ? ` The first 60 are listed.` : '';
  const twins = ' Dots on exactly the same lines are interchangeable, so each move stands for all the moves that swap such dots.';
  return h('div', {},
    h('p', {}, `${moves.length === 1 ? 'There is one winning move' : `There are ${moves.length} winning moves`}. Point at one to see it on the board; press it to pick it.${note}`),
    list,
    h('p', { class: 'small muted' }, twins));
}

// ---------- the bot ----------

let botTimer;
function scheduleBot(pos) {
  clearTimeout(botTimer);
  if (!session.isBotTurn()) return;
  const answer = solver.answer(Solver.question('bot', pos));
  if (!answer) return;
  const game = session.game;
  const wait = Math.max(0, BOT_DELAY - (performance.now() - ui.turnStarted));
  botTimer = setTimeout(() => {
    if (session.game !== game || !session.isBotTurn()) return;
    const take = answer.value?.length ? M.toIds(pos, answer.value) : session.smallestMove();
    session.playBot(take);
    update();
  }, wait);
}

function moveNow() {
  if (!session.isBotTurn()) return;
  const pos = session.position();
  const known = solver.answer(Solver.question('bot', pos))?.value;
  session.playBot(known?.length ? M.toIds(pos, known) : session.smallestMove());
  update();
}

// ---------- notices ----------

let noticeTimer;
let flashTimer;
function showNotice(notice) {
  const el = $('notice');
  el.textContent = notice.text;
  el.className = `notice show${notice.error ? ' error' : ''}`;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => { el.className = 'notice'; }, NOTICE_MS);
  ui.flash = notice.flash ?? [];
  clearTimeout(flashTimer);
  if (ui.flash.length) {
    flashTimer = setTimeout(() => {
      ui.flash = [];
      render();
    }, FLASH_MS);
  }
}

// ---------- the view ----------

function fit() {
  const top = $('stage').querySelector('.stage-top').getBoundingClientRect().height;
  view.fit(M.bounds(session.board), { top: Math.min(top, 80), bottom: 56 });
}
view.onResize = () => {
  if (!ui.fitted) {
    ui.fitted = true;
    fit();
  }
  render();
};

/** Dots inside the box from `a` to `b` (board units). */
function dotsInBox(a, b) {
  const [x0, x1] = [Math.min(a[0], b[0]), Math.max(a[0], b[0])];
  const [y0, y1] = [Math.min(a[1], b[1]), Math.max(a[1], b[1])];
  return session.board.dots.filter((d) => d.x >= x0 && d.x <= x1 && d.y >= y0 && d.y <= y1).map((d) => d.id);
}

view.handlers = {
  // Shift-drag from a dot, or the Line tool on a dot: draw a line from the start.
  pressStart(press) {
    if (session.mode === 'draw' && press.hit.type === 'dot' && (press.shift || ui.tool === 'line')) {
      ui.gesture = { kind: 'stroke', ids: [press.hit.id], cursor: press.world };
      render();
      return 'gesture';
    }
    return 'press';
  },
  dragStart(press) {
    const { hit } = press;
    if (session.mode === 'draw') {
      if (hit.type === 'dot' && (ui.tool === 'dot' || ui.tool === 'move')) {
        // Dragging a picked dot moves everything picked.
        const ids = session.selection.dots.includes(hit.id) ? session.selection.dots : [hit.id];
        session.beginMove();
        ui.gesture = { kind: 'move', anchor: press.world, origins: ids.map((id) => [id, M.dot(session.board, id)]).filter(([, d]) => d) };
        return 'gesture';
      }
      if (ui.tool === 'move' && press.button === 0) {
        ui.gesture = { kind: 'marquee', anchor: press.world, cursor: press.world, base: press.shift ? [...session.selection.dots] : [] };
        return 'gesture';
      }
      return 'pan';
    }
    if (hit.type === 'dot' && session.canSelect()) {
      if (!press.shift) session.clearSelection();
      session.sweepDot(hit.id);
      ui.gesture = { kind: 'sweep', cursor: press.world };
      update();
      return 'gesture';
    }
    return 'pan';
  },
  dragMove(world) {
    const g = ui.gesture;
    if (!g) return;
    if (g.kind === 'stroke') {
      for (const id of view.crossed(g.cursor, world)) if (!g.ids.includes(id)) g.ids.push(id);
      g.cursor = world;
      render();
    } else if (g.kind === 'move') {
      const [dx, dy] = [world[0] - g.anchor[0], world[1] - g.anchor[1]];
      session.moveDots(new Map(g.origins.map(([id, d]) => [id, [d.x + dx, d.y + dy]])));
      render();
    } else if (g.kind === 'marquee') {
      g.cursor = world;
      session.selectDots([...new Set([...g.base, ...dotsInBox(g.anchor, world)])]);
      render();
    } else if (g.kind === 'sweep') {
      for (const id of view.crossed(g.cursor, world)) session.sweepDot(id);
      g.cursor = world;
      update();
    }
  },
  dragEnd(world) {
    const g = ui.gesture;
    ui.gesture = undefined;
    if (!g) return;
    if (g.kind === 'stroke') {
      for (const id of view.crossed(g.cursor, world)) if (!g.ids.includes(id)) g.ids.push(id);
      if (g.ids.length === 1) session.toggleDot(g.ids[0]);
      else session.makeLine(g.ids);
    } else if (g.kind === 'move') {
      session.endMove();
    }
    update();
  },
  cancel() {
    const g = ui.gesture;
    ui.gesture = undefined;
    if (g?.kind === 'move') session.cancelMove();
    if (g?.kind === 'marquee') session.selectDots(g.base);
    update();
  },
  click(press) {
    const { hit, button, world, shift } = press;
    if (button === 1) return;
    if (session.mode === 'play') {
      if (button === 0 && hit.type === 'dot') session.clickDot(hit.id);
      else if (button === 0 && hit.type === 'line') session.selectLineDots(hit.index);
      else session.clearSelection();
      return update();
    }
    if (button === 2 || ui.tool === 'erase') {
      if (hit.type === 'dot') session.deleteDot(hit.id);
      else if (hit.type === 'line') session.deleteLine(hit.index);
      else if (button === 2) session.clearSelection();
      else session.info('Tap a dot or a line to delete it.');
      return update();
    }
    if (hit.type === 'dot') session.toggleDot(hit.id);
    else if (hit.type === 'line') session.toggleLine(hit.index);
    else if (ui.tool === 'dot' && (shift || (session.selection.dots.length === 0 && session.selection.line === null))) {
      session.addDot(world[0], world[1], shift);
    } else session.clearSelection();
    update();
  },
  hover(hit) {
    const cursor = session.mode === 'draw'
      ? (ui.tool === 'erase' && hit.type !== 'empty' ? 'not-allowed' : hit.type === 'dot' ? (ui.tool === 'line' ? 'crosshair' : 'grab') : hit.type === 'line' ? 'pointer' : ui.tool === 'dot' ? 'copy' : 'default')
      : hit.type !== 'empty' && session.canSelect() ? 'pointer' : 'default';
    view.el.style.cursor = cursor;
  },
};

// ---------- keyboard ----------

/** The nearest live dot from `id` roughly in direction [dx, dy] (as in BoardView). */
function neighbour(id, [dx, dy]) {
  const from = M.dot(session.board, id);
  let best;
  let bestScore = Infinity;
  for (const d of session.board.dots) {
    if (d.id === id || !session.isLive(d.id)) continue;
    const along = (d.x - from.x) * dx + (d.y - from.y) * dy;
    const across = Math.abs((d.x - from.x) * dy - (d.y - from.y) * dx);
    if (along <= 0 || across > along * 1.5) continue;
    const score = along + 2 * across;
    if (score < bestScore) [best, bestScore] = [d.id, score];
  }
  return best;
}

/** The live dot nearest to the middle of the view. */
function centreDot() {
  const { w, h: height, left, top } = view.size;
  const [cx, cy] = view.toWorld(left + w / 2, top + height / 2);
  let best;
  let bestDistance = Infinity;
  for (const d of session.board.dots) {
    if (!session.isLive(d.id)) continue;
    const distance = Math.hypot(d.x - cx, d.y - cy);
    if (distance < bestDistance) [best, bestDistance] = [d.id, distance];
  }
  return best;
}

function keepInView(id) {
  const d = M.dot(session.board, id);
  if (!d) return;
  const [x, y] = view.screenOf(d);
  const { w, h: height } = view.size;
  const margin = 48;
  const dx = x < margin ? margin - x : x > w - margin ? w - margin - x : 0;
  const dy = y < margin + 40 ? margin + 40 - y : y > height - margin ? height - margin - y : 0;
  if (dx || dy) view.pan(dx, dy);
}

/** Adds a dot beside the keyboard cursor (or in the middle of the view) and picks it. */
function addDotNearby() {
  const from = ui.focus !== undefined ? M.dot(session.board, ui.focus) : undefined;
  const { w, h: height, left, top } = view.size;
  let [x, y] = from ? [from.x + 1, from.y] : view.toWorld(left + w / 2, top + height / 2);
  // Step right past dots already there.
  while (session.board.dots.some((d) => Math.hypot(d.x - x, d.y - y) < 0.5)) x += 1;
  const id = session.addDot(x, y);
  if (id !== undefined) {
    ui.focus = id;
    keepInView(id);
  }
  update();
}

const DIRECTIONS = { ArrowRight: [1, 0], ArrowLeft: [-1, 0], ArrowDown: [0, 1], ArrowUp: [0, -1] };

view.el.addEventListener('keydown', (event) => {
  const direction = DIRECTIONS[event.key];
  if (!direction || event.ctrlKey || event.metaKey || event.altKey) return;
  event.preventDefault();
  view.el.classList.add('kbd');
  if (event.shiftKey && session.mode === 'draw') {
    // Move the picked dots (or the one under the cursor) half a step.
    const ids = session.selection.dots.length ? session.selection.dots : ui.focus !== undefined ? [ui.focus] : [];
    if (ids.length === 0) return;
    session.beginMove();
    session.moveDots(new Map(ids.map((id) => {
      const d = M.dot(session.board, id);
      return [id, [d.x + direction[0] * 0.5, d.y + direction[1] * 0.5]];
    })));
    session.endMove();
    update();
    return;
  }
  const next = ui.focus === undefined || !session.isLive(ui.focus) ? centreDot() : neighbour(ui.focus, direction);
  if (next !== undefined) {
    ui.focus = next;
    keepInView(next);
    render();
  }
});

view.el.addEventListener('focus', () => {
  if (ui.focus === undefined) {
    ui.focus = centreDot();
    render();
  }
});

const typing = (target) => target.closest?.('input, select, textarea');

document.addEventListener('keydown', (event) => {
  if (typing(event.target)) return;
  const onButton = event.target.closest?.('button, a, summary');
  const onBoard = event.target === view.el;
  const ctrl = event.ctrlKey || event.metaKey;
  const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
  const draw = session.mode === 'draw';
  let handled = true;
  if (ctrl && key === 'z') event.shiftKey ? session.redo() : session.undo();
  else if (ctrl && key === 'y') session.redo();
  else if (ctrl && key === 'a') session.selectAll();
  else if (ctrl || event.altKey) handled = false;
  else if (key === 'Escape') {
    if (ui.gesture) view.handlers.cancel();
    else if (session.isHinting()) session.toggleHint();
    else session.clearSelection();
  } else if (key === ' ' && onBoard && ui.focus !== undefined) {
    if (draw) session.toggleDot(ui.focus);
    else session.clickDot(ui.focus);
  } else if ((key === 'Enter' || key === ' ') && !onButton) {
    if (draw && key === 'Enter') session.makeLineFromSelection();
    else if (!draw) session.take();
    else handled = false;
  } else if (draw && key === 'l') session.makeLineFromSelection();
  else if (draw && (key === 'Delete' || key === 'Backspace' || key === 'x')) {
    if (session.selection.dots.length === 0 && session.selection.line === null && ui.focus !== undefined && onBoard) session.deleteDot(ui.focus);
    else session.deleteSelection();
  } else if (draw && key === 'n') return addDotNearby();
  else if (key === 'g') session.toggleReveal();
  else if (key === 'a') toggleLive();
  else if (key === 'h') toggleHint();
  else if (key === 'f') fit();
  else if (key === '+' || key === '=') view.zoom(1.25);
  else if (key === '-' || key === '_') view.zoom(0.8);
  else handled = false;
  if (!handled) return;
  event.preventDefault();
  update();
});

// ---------- panel ----------

function toggleLive() {
  session.toggleAnalysis();
  store.set('analysis', session.analysis ? '1' : '0');
  solver.resume();
}

function toggleHint() {
  session.toggleHint();
  solver.resume();
}

function setMode(mode) {
  session.setMode(mode);
  ui.hover = undefined;
  update();
}

$('mode').addEventListener('click', (event) => {
  const mode = event.target.closest('button')?.dataset.mode;
  if (mode) setMode(mode);
});
$('tools').addEventListener('click', (event) => {
  const tool = event.target.closest('button')?.dataset.tool;
  if (!tool) return;
  ui.tool = tool;
  store.set('tool', tool);
  render();
});
$('opponent').addEventListener('click', (event) => {
  const opponent = event.target.closest('button')?.dataset.opponent;
  if (!opponent || opponent === session.opponent) return;
  session.opponent = opponent;
  store.set('opponent', opponent);
  session.newGame();
  update();
});
$('bot-side').addEventListener('click', (event) => {
  const side = event.target.closest('button')?.dataset.side;
  if (side === undefined || Number(side) === session.botSide) return;
  session.botSide = Number(side);
  store.set('bot-side', side);
  session.newGame();
  update();
});

const on = (id, f) => $(id).addEventListener('click', () => {
  f();
  update();
});
on('make-line', () => session.makeLineFromSelection());
on('delete', () => session.deleteSelection());
on('add-dot', () => addDotNearby());
on('select-all', () => session.selectAll());
on('draw-undo', () => session.undo());
on('draw-redo', () => session.redo());
on('play-undo', () => session.undo());
on('play-redo', () => session.redo());
on('clear-board', () => session.clearBoard());
on('take', () => session.take());
on('clear-pick', () => session.clearSelection());
on('hint', () => toggleHint());
on('restart', () => session.newGame());
on('reveal', () => {
  session.toggleReveal();
  solver.resume();
});
on('live', () => toggleLive());
on('stop', () => solver.stop());
on('move-now', () => moveNow());
on('zoom-in', () => view.zoom(1.25));
on('zoom-out', () => view.zoom(0.8));
on('fit', () => fit());
on('copy-link', () => copyLink());

async function copyLink() {
  save();
  const field = $('link-field');
  field.hidden = false;
  field.value = location.href;
  try {
    await navigator.clipboard.writeText(location.href);
    session.info('The link to this board is copied. Anyone who opens it gets this board.');
  } catch {
    field.select();
    session.info('Copying is blocked here, so the link is in the box below to copy by hand.');
  }
  update();
}

// ---------- presets ----------

const PRESETS = {
  heaps: { sizes: [['heaps', '3 4 5', 'text']], help: 'One row per heap; a move takes any number of dots from one row.' },
  rect: { sizes: [['rows', 3], ['columns', 4]], help: 'Every row and every column is a line.' },
  triangle: { sizes: [['side', 4]], help: 'Lines run in three directions.' },
  kayles: { sizes: [['pins', 8]], help: 'A move takes one pin or two neighbours.' },
  complete: { sizes: [['dots', 5]], help: 'Every pair of dots is a line.' },
  cuboid: { sizes: [['x', 2], ['y', 2], ['z', 2]], help: 'A box of dots with lines along its three axes.' },
};

function showPresetSizes() {
  const kind = $('preset-kind').value;
  const preset = PRESETS[kind];
  const saved = JSON.parse(store.get(`preset-${kind}`) ?? 'null');
  $('preset-sizes').replaceChildren(...preset.sizes.map(([name, value, type], i) => h('label', { class: 'field' },
    h('span', {}, name),
    h('input', type === 'text'
      ? { type: 'text', name, value: saved?.[i] ?? value, inputmode: 'numeric', size: 8, 'aria-label': name }
      : { type: 'number', name, value: saved?.[i] ?? value, min: 1, max: 128, 'aria-label': name }),
  )));
  $('preset-help').textContent = preset.help;
}
$('preset-kind').addEventListener('change', showPresetSizes);

$('preset').addEventListener('submit', async (event) => {
  event.preventDefault();
  const kind = $('preset-kind').value;
  const values = [...$('preset-sizes').querySelectorAll('input')].map((input) => input.value);
  try {
    const board = await presetBoard(kind, values);
    store.set(`preset-${kind}`, JSON.stringify(values));
    session.replaceBoard(board);
    session.info(`Loaded a board with ${board.dots.length} dots and ${board.lines.length} lines.`);
  } catch (error) {
    session.error(error.message);
  }
  update();
});

/** A preset built by the engine (the same boards as in the article), as an editable board. */
async function presetBoard(kind, values) {
  const nums = (kind === 'heaps' ? values[0].split(/[\s,]+/).filter(Boolean) : values).map(Number);
  if (nums.length === 0 || nums.some((n) => !Number.isInteger(n) || n < 1)) {
    throw new Error('Sizes must be whole numbers of at least 1.');
  }
  const total = { heaps: nums.reduce((a, b) => a + b, 0), rect: nums[0] * nums[1], triangle: (nums[0] * (nums[0] + 1)) / 2, kayles: nums[0], complete: nums[0], cuboid: nums[0] * nums[1] * nums[2] }[kind];
  if (total > M.MAX_DOTS) {
    throw new Error(`That board would have ${total} dots, but the solver handles at most ${M.MAX_DOTS}.`);
  }
  if (kind === 'triangle' && nums[0] > 11) throw new Error('A triangle can have a side of at most 11 here.');
  const nim = await loadEngine();
  const engineBoard = {
    heaps: () => nim.Board.heaps(nums),
    rect: () => nim.Board.rect(nums[0], nums[1]),
    triangle: () => nim.Board.triangle(nums[0]),
    kayles: () => nim.Board.kayles(nums[0]),
    complete: () => nim.completeGraph(nums[0]),
    cuboid: () => nim.cuboid(nums[0], nums[1], nums[2]),
  }[kind]();
  const data = boardData(engineBoard);
  engineBoard.free();
  if (kind === 'kayles') {
    // Neighbouring pairs would overlap on one row: zigzag them, as NIM Studio does.
    for (const label of data.labels) {
      data.xy[2 * label] = label * 0.8;
      data.xy[2 * label + 1] = (label % 2) * 0.6;
    }
  }
  return M.fromEngineData(data);
}

// ---------- start ----------

async function start() {
  const saved = (key, fallback) => store.get(key) ?? fallback;
  ui.tool = ['dot', 'line', 'move', 'erase'].includes(saved('tool')) ? saved('tool') : 'dot';
  session.opponent = saved('opponent', 'human') === 'bot' ? 'bot' : 'human';
  session.botSide = saved('bot-side', '1') === '0' ? 0 : 1;
  session.analysis = saved('analysis', '0') === '1';
  showPresetSizes();

  const fromHash = location.hash.slice(1);
  let board;
  if (fromHash) {
    try {
      board = decodeBoard(decodeURIComponent(fromHash));
    } catch (error) {
      session.error(error.message);
    }
  }
  if (!board) {
    const code = store.get('board');
    try {
      if (code) board = decodeBoard(code);
    } catch {
      board = undefined;
    }
  }
  if (!board) {
    try {
      board = await presetBoard('rect', ['3', '4']);
    } catch (error) {
      session.error(`The engine did not load: ${error.message}`);
      board = M.emptyBoard();
    }
  }
  session.board = board;
  session.gameTopology = M.topologyKey(board);
  session.fitRequested = true;
  update();
}

// Opening another board's link in this tab.
window.addEventListener('hashchange', () => {
  const code = location.hash.slice(1);
  if (!code || code === encodeBoard(session.board)) return;
  try {
    session.replaceBoard(decodeBoard(decodeURIComponent(code)));
  } catch (error) {
    session.error(error.message);
  }
  update();
});

// Keep the "thinking" timer ticking.
setInterval(() => {
  if (solver.thinking) render();
}, 250);

start();
