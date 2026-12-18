// Section 1: play against the bot on a few small boards.

import { BoardView, button, choice, figure, h, nimberText, sleep, timed, toggle } from './lib/index.js';

const BOARDS = [
  ['Heaps 3·4·5', (nim) => nim.Board.heaps([3, 4, 5])],
  ['Square 3×3', (nim) => nim.Board.rect(3, 3)],
  ['Grid 3×4', (nim) => nim.Board.rect(3, 4)],
  ['Triangle', (nim) => nim.Board.triangle(4)],
];

figure('#fig-play [data-figure="play"]', (el, nim) => {
  let make = BOARDS[0][1];
  let board = make(nim);
  let botTurn = false;
  let round = 0; // a new game makes a bot move still in progress stale

  const status = h('p', { class: 'status', role: 'status', 'aria-live': 'polite' });
  const nimberLine = h('p', { class: 'status', hidden: true });
  const holder = h('div');
  const view = new BoardView(holder, { board, interactive: true, label: 'board to play on' });

  const take = button('Take', () => playerMove(), { primary: true });
  const clear = button('Clear', () => view.clearSelection());
  const hint = button('Hint', () => showHint());
  const showNimber = toggle('Show nimber', () => updateNimber());
  const botStarts = toggle('Bot starts', () => newGame());
  const again = button('New game', () => newGame());

  el.append(
    choice(BOARDS, (value) => { make = value; newGame(); }, { label: 'board' }),
    holder,
    status,
    h('div', { class: 'controls' }, take, clear, hint, h('span', { class: 'spacer' }), showNimber, botStarts, again),
    nimberLine,
  );

  view.onSelect = () => {
    view.unmark('hint');
    updateButtons();
  };

  function say(text, mood = '') {
    status.textContent = text;
    status.className = `status ${mood}`;
  }

  function updateButtons() {
    const playing = !botTurn && !board.isOver();
    take.disabled = !playing || !board.isMove(view.selection);
    clear.disabled = !playing || view.selection.length === 0;
    hint.disabled = !playing;
  }

  function updateNimber() {
    nimberLine.hidden = !showNimber.on;
    if (!showNimber.on) return;
    if (board.isOver()) {
      nimberLine.textContent = 'The nimber is ∗0, because no dots are left and the player to move has lost.';
      return;
    }
    const n = nim.nimber(board);
    const who = botTurn ? 'the bot' : 'you';
    nimberLine.textContent = `Nimber of this position: ${nimberText(n)}. ${
      n === 0 ? `Whoever moves now (${who}) loses against perfect play.` : `Whoever moves now (${who}) can force a win.`
    }`;
  }

  function show(next) {
    board = next;
    view.unmark();
    view.setBoard(board);
    updateNimber();
    updateButtons();
  }

  function newGame() {
    round += 1;
    botTurn = false;
    show(make(nim));
    // Solve once up front, so hints and the bot answer at once.
    timed('firstSolve', () => nim.nimber(board));
    if (botStarts.on) botMove();
    else yourTurn();
  }

  function yourTurn() {
    botTurn = false;
    view.setInteractive(true);
    updateButtons();
    updateNimber();
    say('It is your move. Pick dots on one line and press Take.');
  }

  function playerMove() {
    const selection = view.selection;
    if (botTurn || !board.isMove(selection)) return;
    view.clearSelection();
    show(board.play(selection));
    if (board.isOver()) say('You took the last dot. You win!', 'win');
    else botMove();
  }

  async function botMove() {
    const thisRound = round;
    botTurn = true;
    view.setInteractive(false);
    updateButtons();
    updateNimber();
    say('The bot is thinking…');
    await sleep(350);
    if (round !== thisRound) return;
    const move = timed('firstBotMove', () => nim.botMove(board));
    view.mark(move, 'bot');
    await sleep(700);
    if (round !== thisRound) return;
    show(board.play(move));
    if (board.isOver()) {
      botTurn = false;
      updateButtons();
      say('The bot took the last dot and wins this round.', 'lose');
    } else {
      yourTurn();
    }
  }

  function showHint() {
    const win = nim.winningMove(board);
    if (win) {
      view.setSelection(win);
      view.mark(win, 'hint');
      say(win.length === 1
        ? 'Taking the green dot wins: after it the bot cannot win as long as you keep playing well.'
        : `Taking the ${win.length} green dots wins: after it the bot cannot win as long as you keep playing well.`);
    } else {
      say('No move wins from this position, because a perfect player has an answer to each of them. Your best chance is a small move and a mistake by the bot.');
    }
    updateButtons();
  }

  newGame();
});
