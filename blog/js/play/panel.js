// The panel beside the board and the lines over it: shows what the studio
// says (Studio.view()) and turns buttons into the studio's commands. Every
// sentence comes from the studio; this file only puts it in place.

import { h, nimberBadge } from '../lib/ui.js';

const $ = (id) => document.getElementById(id);

/** A sentence from the studio: strings, and { nimber } shown as badges. */
const pieces = (list) => list.map((p) => (typeof p === 'string' ? p : nimberBadge(p.nimber)));

const checked = (group, attribute, value) => {
  for (const b of $(group).querySelectorAll('button')) b.setAttribute('aria-checked', String(b.dataset[attribute] === value));
};

export class Panel {
  /**
   * @param {object} options
   * @param {(name: string, value?: string) => void} options.command   runs a studio command
   * @param {(kind: string, sizes: string[]) => void} options.loadPreset
   * @param {() => void} options.save         saves the board as a file
   * @param {() => void} options.open         lets the reader pick a board file
   * @param {() => void} options.copyLink
   * @param {() => void} options.stop         stops the solver
   */
  constructor({ command, loadPreset, save, open, copyLink, stop }) {
    this.command = command;
    this.shown = {}; // what was last put on the page, by part, to skip unchanged parts
    this.presetKind = undefined;

    const radio = (group, attribute, name) => $(group).addEventListener('click', (event) => {
      const value = event.target.closest('button')?.dataset[attribute];
      if (value !== undefined) command(name, value);
    });
    radio('mode', 'mode', 'mode');
    radio('tools', 'tool', 'tool');
    radio('opponent', 'opponent', 'opponent');
    radio('bot-side', 'botFirst', 'bot-first');

    const buttons = {
      'make-line': 'make-line', delete: 'delete', 'add-dot': 'add-dot', 'select-all': 'select-all',
      'edit-undo': 'undo', 'edit-redo': 'redo', 'clear-board': 'clear',
      take: 'take', 'clear-pick': 'unpick', hint: 'hint', 'play-undo': 'undo', 'play-redo': 'redo', 'new-game': 'new-game',
      reveal: 'reveal', live: 'live', 'move-now': 'move-now', resume: 'resume',
      'zoom-in': 'zoom-in', 'zoom-out': 'zoom-out', fit: 'fit',
    };
    for (const [id, name] of Object.entries(buttons)) $(id).addEventListener('click', () => command(name));
    $('stop').addEventListener('click', stop);
    $('save-file').addEventListener('click', save);
    $('open-file').addEventListener('click', open);
    $('copy-link').addEventListener('click', copyLink);

    $('preset-kind').addEventListener('change', () => command('preset-kind', $('preset-kind').value));
    $('preset').addEventListener('submit', (event) => {
      event.preventDefault();
      loadPreset($('preset-kind').value, [...$('preset-sizes').querySelectorAll('input')].map((input) => input.value));
    });

    // The winning moves in the analysis: point at one to see it, press to pick it.
    const out = $('analysis-out');
    const move = (event) => event.target.closest?.('button[data-move]')?.dataset.move;
    out.addEventListener('pointerover', (event) => { if (move(event) !== undefined) command('preview', move(event)); });
    out.addEventListener('pointerout', (event) => { if (move(event) !== undefined) command('preview', ''); });
    out.addEventListener('focusin', (event) => { if (move(event) !== undefined) command('preview', move(event)); });
    out.addEventListener('focusout', (event) => { if (move(event) !== undefined) command('preview', ''); });
    out.addEventListener('click', (event) => {
      if (move(event) !== undefined) command('pick', move(event));
      else if (event.target.closest?.('button[data-resume]')) command('resume');
    });
  }

  /** Runs `draw` only when `value` differs from the last one drawn under `part`. */
  #changed(part, value) {
    const key = JSON.stringify(value);
    if (this.shown[part] === key) return false;
    this.shown[part] = key;
    return true;
  }

  render(shown) {
    const playing = shown.mode === 'play';
    checked('mode', 'mode', shown.mode);
    checked('tools', 'tool', shown.tool);
    $('edit-panel').hidden = playing;
    $('play-panel').hidden = !playing;
    $('stage').dataset.mode = shown.mode;

    const edit = shown.edit;
    $('tool-help').textContent = edit.toolHelp;
    $('make-line').disabled = !edit.canMakeLine;
    $('delete').disabled = !edit.canDelete;
    $('edit-undo').disabled = !edit.canUndo;
    $('edit-redo').disabled = !edit.canRedo;
    $('clear-board').disabled = !edit.canClear;
    $('select-all').disabled = !edit.canSelectAll;
    $('counts').textContent = edit.counts;
    this.#presets(shown.presets);

    const play = shown.play;
    checked('opponent', 'opponent', play.opponent);
    checked('bot-side', 'botFirst', play.botFirst ? 'yes' : 'no');
    $('bot-side').hidden = play.opponent !== 'bot';
    $('turn').textContent = play.turn;
    $('turn').className = `status turn ${play.tone}`;
    $('take').disabled = !play.canTake;
    $('clear-pick').disabled = !play.canUnpick;
    $('hint').disabled = !play.canHint && !play.hinting;
    $('hint').setAttribute('aria-pressed', String(play.hinting));
    $('hint-text').textContent = play.hint ?? '';
    $('play-undo').disabled = !play.canUndo;
    $('play-redo').disabled = !play.canRedo;

    const analysis = shown.analysis;
    $('reveal').setAttribute('aria-pressed', String(analysis.reveal));
    $('live').setAttribute('aria-pressed', String(analysis.live));
    $('analysis-quiet').hidden = !analysis.quiet;
    if (this.#changed('analysis', analysis.blocks)) $('analysis-out').replaceChildren(...analysis.blocks.map(block));

    this.#stage(shown);
  }

  #presets(presets) {
    const select = $('preset-kind');
    if (this.#changed('preset-kinds', presets.kinds.map((k) => [k.key, k.name]))) {
      select.replaceChildren(...presets.kinds.map((k) => h('option', { value: k.key }, k.name)));
    }
    const kind = presets.kinds.find((k) => k.key === presets.kind);
    if (select.value !== kind.key) select.value = kind.key;
    // Rebuild the size fields only for another kind, so typing is never undone.
    if (this.presetKind === kind.key) return;
    this.presetKind = kind.key;
    $('preset-sizes').replaceChildren(...kind.sizes.map(([name, value]) => h('label', { class: 'field' },
      h('span', {}, name),
      h('input', kind.key === 'heaps'
        ? { type: 'text', name, value, inputmode: 'numeric', size: 8, 'aria-label': name }
        : { type: 'number', name, value, min: 1, max: 16, 'aria-label': name }),
    )));
    $('preset-help').textContent = kind.help;
  }

  #stage(shown) {
    const status = $('stage-status');
    if (this.#changed('status', shown.status)) {
      const { chip, text, tone } = shown.status;
      const out = [];
      if (chip) out.push(h('span', { class: `chip ${chip[0]}`, 'aria-hidden': 'true' }, chip[1]), ' ');
      out.push(...pieces(text));
      status.replaceChildren(...out);
      status.className = `stage-status ${tone}`;
    }

    const thinking = shown.thinking;
    $('thinking').hidden = !thinking;
    if (thinking) {
      $('thinking-text').textContent = thinking.text;
      $('stop').hidden = !thinking.stop;
      $('move-now').hidden = !thinking.moveNow;
      $('resume').hidden = !thinking.resume;
    }

    const notice = $('notice');
    if (shown.notice) {
      notice.textContent = shown.notice.text;
      notice.className = `notice show${shown.notice.error ? ' error' : ''}`;
    } else {
      notice.className = 'notice';
    }

    const empty = $('stage-empty');
    empty.hidden = !shown.board.empty;
    empty.textContent = shown.board.empty ?? '';
  }
}

/** One block of the analysis, as the studio describes it. */
function block(b) {
  switch (b.kind) {
    case 'text':
      return h('p', { class: b.class }, ...pieces(b.text));
    case 'stopped':
      return h('p', { class: 'muted' }, `${b.text} `, h('button', { type: 'button', 'data-resume': '' }, 'Go on'));
    case 'parts':
      return h('div', { class: 'parts' },
        h('p', {}, b.intro),
        h('table', { class: 'parts-table' },
          h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, 'Piece'), h('th', { scope: 'col' }, 'Size'), h('th', { scope: 'col' }, 'Nimber'))),
          h('tbody', {},
            ...b.rows.map((row) => h('tr', {},
              h('th', { scope: 'row' }, h('span', { class: `piece part-${row.part % 6}` }, row.letter)),
              h('td', {}, row.size),
              h('td', {}, nimberBadge(row.nimber)))),
            h('tr', { class: 'total' }, h('th', { scope: 'row' }, 'XOR'), h('td', {}), h('td', {}, nimberBadge(b.total))))));
    case 'moves':
      return h('div', {},
        h('p', {}, b.intro),
        h('ul', { class: 'winning-moves', 'aria-label': 'winning moves' },
          ...b.moves.map((label, i) => h('li', {}, h('button', { type: 'button', 'data-move': String(i) }, label)))),
        h('p', { class: 'small muted' }, b.note));
    default:
      return '';
  }
}
