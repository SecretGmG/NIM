// Where the studio's board lives between visits: in the address
// (play.html#1.…, so that a link opens the board) and in localStorage, with
// the settings. The texts themselves (the link code, the settings) come
// from the studio; this file only keeps them. The page's own choices, which
// the studio knows nothing about (the background), are kept here too.

const KEY = 'nim-studio';

const storage = {
  get(name) {
    try {
      return localStorage.getItem(`${KEY}:${name}`);
    } catch {
      return null;
    }
  },
  set(name, value) {
    try {
      localStorage.setItem(`${KEY}:${name}`, value);
    } catch {
      // Storage may be off (private windows); the page works without it.
    }
  },
};

/** A choice the page keeps for itself (the background), or null. */
export const preference = (name) => storage.get(name);
export const prefer = (name, value) => storage.set(name, value);

/** The link code in the address, if any. */
export const addressCode = () => decodeURIComponent(location.hash.slice(1));

/** What was kept from the last visit: { settings, board } (texts or null). */
export function restore() {
  // The page used to keep the board under 'nim-play'; take it over once.
  let board = storage.get('board');
  if (board === null) {
    try {
      board = localStorage.getItem('nim-play:board');
    } catch {
      board = null;
    }
  }
  return { settings: storage.get('settings'), board };
}

/** Keeps the studio's board and settings; puts the board in the address. */
export function keep(studio) {
  const code = studio.link();
  storage.set('board', code);
  storage.set('settings', studio.settings());
  if (addressCode() !== code) history.replaceState(null, '', `${location.pathname}${location.search}#${code}`);
  return code;
}

/** The address of this board, to share. */
export const shareable = () => location.href;
