// Saving the board as a file and opening one, in the studio's JSON format,
// and copying the link to the board. The sentences that say how it went
// come from the studio (the command "shared"). The file's contents come from the
// studio (Studio.file) and go back to it (Studio.openFile).

import { keep, shareable } from './store.js';

const $ = (id) => document.getElementById(id);

/** Offers the board as board.json to download. */
export function saveFile(studio) {
  const blob = new Blob([studio.file()], { type: 'application/json' });
  const url = URL.createObjectURL(blob);
  const a = Object.assign(document.createElement('a'), { href: url, download: 'board.json' });
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

/** Lets the reader pick a board file; `opened(name, text)` gets its text. */
export function openFile(opened) {
  const input = $('file-input');
  input.value = '';
  input.onchange = async () => {
    const file = input.files?.[0];
    if (file) opened(file.name, await file.text());
  };
  input.click();
}

/** Copies the link to the board; returns how: "copied", or "shown" when copying is blocked. */
export async function copyLink(studio) {
  keep(studio);
  const field = $('link-field');
  field.hidden = false;
  field.value = shareable();
  try {
    await navigator.clipboard.writeText(field.value);
    return 'copied';
  } catch {
    field.select();
    return 'shown';
  }
}
