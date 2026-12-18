// A board as a short text for the address (play.html#1.…) and for
// localStorage. No DOM; runs under node.
//
// Version 1: "1." followed by base64url bytes of unsigned LEB128 varints:
//   dot count, then per dot the change in x and in y from the previous dot
//   (tenths of a unit, zigzag-encoded so small negative steps stay small),
//   line count, then per line its length and its dot indices in increasing
//   order, each as the gap from the previous one.
// A 10×10 rectangle takes about 560 characters.

import { MAX_DOTS, addLine, emptyBoard } from './model.js';

const VERSION = '1';

export function encodeBoard(board) {
  const bytes = [];
  const put = (n) => {
    do {
      let b = n & 0x7f;
      n >>>= 7;
      if (n) b |= 0x80;
      bytes.push(b);
    } while (n);
  };
  const zigzag = (n) => (n << 1) ^ (n >> 31);
  put(board.dots.length);
  let [px, py] = [0, 0];
  for (const d of board.dots) {
    const [x, y] = [Math.round(d.x * 10), Math.round(d.y * 10)];
    put(zigzag(x - px) >>> 0);
    put(zigzag(y - py) >>> 0);
    [px, py] = [x, y];
  }
  const index = new Map(board.dots.map((d, i) => [d.id, i]));
  put(board.lines.length);
  for (const line of board.lines) {
    const ids = line.map((id) => index.get(id)).sort((a, b) => a - b);
    put(ids.length);
    let previous = -1;
    for (const i of ids) {
      put(i - previous - 1);
      previous = i;
    }
  }
  return `${VERSION}.${toBase64Url(bytes)}`;
}

/** The board in `text`; throws an Error saying what is wrong. */
export function decodeBoard(text) {
  const [version, data] = text.split('.', 2);
  if (version !== VERSION || data === undefined) throw new Error('This link holds a board in a format this page does not know.');
  const bytes = fromBase64Url(data);
  let at = 0;
  const get = () => {
    let n = 0;
    let shift = 0;
    for (;;) {
      if (at >= bytes.length || shift > 28) throw new Error('This link holds a damaged board.');
      const b = bytes[at++];
      n |= (b & 0x7f) << shift;
      shift += 7;
      if (!(b & 0x80)) return n >>> 0;
    }
  };
  const unzigzag = (n) => (n >>> 1) ^ -(n & 1);
  const count = get();
  if (count > MAX_DOTS) throw new Error(`This link holds more than ${MAX_DOTS} dots.`);
  let board = emptyBoard();
  let [x, y] = [0, 0];
  for (let i = 0; i < count; i++) {
    x += unzigzag(get());
    y += unzigzag(get());
    board.dots.push({ id: i, x: x / 10, y: y / 10 });
  }
  board.next = count;
  const lines = get();
  for (let l = 0; l < lines; l++) {
    const length = get();
    if (length > count) throw new Error('This link holds a damaged board.');
    const ids = [];
    let previous = -1;
    for (let k = 0; k < length; k++) {
      previous += get() + 1;
      if (previous >= count) throw new Error('This link holds a damaged board.');
      ids.push(previous);
    }
    const added = addLine(board, ids);
    if (added.board) board = added.board;
  }
  if (at !== bytes.length) throw new Error('This link holds a damaged board.');
  return board;
}

const ALPHABET = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';

function toBase64Url(bytes) {
  let out = '';
  for (let i = 0; i < bytes.length; i += 3) {
    const [a, b = 0, c = 0] = bytes.slice(i, i + 3);
    const n = (a << 16) | (b << 8) | c;
    const chars = Math.min(4, Math.ceil(((bytes.length - i) * 8) / 6));
    for (let k = 0; k < chars; k++) out += ALPHABET[(n >> (18 - 6 * k)) & 63];
  }
  return out;
}

function fromBase64Url(text) {
  const bytes = [];
  let bits = 0;
  let value = 0;
  for (const ch of text) {
    const v = ALPHABET.indexOf(ch);
    if (v < 0) throw new Error('This link holds a damaged board.');
    value = ((value << 6) | v) & 0xffff;
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      bytes.push((value >> bits) & 0xff);
    }
  }
  return bytes;
}
