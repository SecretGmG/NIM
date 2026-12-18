// Small helpers for figures: mounting, buttons, nimbers, motion.

import { loadEngine } from './engine.js';

/** Whether the reader asked for less motion. */
export const reducedMotion = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

/** Waits `ms` milliseconds (much less when the reader asked for less motion). */
export const sleep = (ms) => new Promise((done) => setTimeout(done, reducedMotion() ? Math.min(ms, 60) : ms));

/** The value of a CSS variable from theme.css, e.g. color('--red'). */
export const color = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

/**
 * Sets up a figure once it comes near the screen and the engine is loaded:
 *
 *   figure('#fig-play', (el, nim) => { ... });
 *
 * `el` is the element matching `selector` (usually a <div> inside a <figure>);
 * it shows "loading…" until then, and the error if `setup` throws.
 */
export function figure(selector, setup) {
  const el = document.querySelector(selector);
  if (!el) {
    console.warn(`figure ${selector} not found`);
    return;
  }
  el.innerHTML = '<p class="loading">loading…</p>';
  const start = async () => {
    try {
      const nim = await loadEngine();
      el.innerHTML = '';
      await setup(el, nim);
    } catch (error) {
      console.error(selector, error);
      el.innerHTML = '';
      el.append(h('p', { class: 'error' }, `This figure failed: ${error.message ?? error}`));
    }
  };
  const observer = new IntersectionObserver((entries) => {
    if (entries.some((entry) => entry.isIntersecting)) {
      observer.disconnect();
      start();
    }
  }, { rootMargin: '600px 0px' });
  observer.observe(el);
}

/** Creates an element: h('button', { class: 'primary', onclick }, 'Take'). */
export function h(tag, attributes = {}, ...children) {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(attributes)) {
    if (key.startsWith('on')) el.addEventListener(key.slice(2), value);
    else if (value === true) el.setAttribute(key, '');
    else if (value !== false && value != null) el.setAttribute(key, value);
  }
  el.append(...children);
  return el;
}

/** A button: button('Hint', () => ..., { primary: true }). */
export function button(label, onClick, { primary = false, title } = {}) {
  return h('button', { type: 'button', class: primary ? 'primary' : null, title, onclick: onClick }, label);
}

/** An on/off button. `onChange(on)` runs on every press; `.on` reads the state. */
export function toggle(label, onChange, on = false) {
  const el = button(label, () => {
    el.on = !el.on;
    el.setAttribute('aria-pressed', String(el.on));
    onChange(el.on);
  });
  el.on = on;
  el.setAttribute('aria-pressed', String(on));
  return el;
}

/**
 * A group of buttons of which one is chosen, like radio buttons:
 * choice([['3×3', a], ['3×4', b]], (value) => ...).
 */
export function choice(options, onChange, { label, initial = 0 } = {}) {
  const group = h('div', { class: 'controls', role: 'radiogroup', 'aria-label': label });
  const buttons = options.map(([text, value], i) => {
    const el = h('button', { type: 'button', role: 'radio', 'aria-checked': String(i === initial) }, text);
    el.addEventListener('click', () => {
      buttons.forEach((other) => other.setAttribute('aria-checked', String(other === el)));
      onChange(value);
    });
    return el;
  });
  group.append(...buttons);
  return group;
}

/** A nimber as text: ∗3. */
export const nimberText = (n) => `∗${n}`;

/** A nimber as a badge element. */
export const nimberBadge = (n) => h('span', { class: 'nimber' }, nimberText(n));

/** Typesets TeX into `el` at run time (prefer \( \) in the HTML: it is rendered at build time). */
export async function renderMaths(el, tex, displayMode = false) {
  const { default: katex } = await import('../../vendor/katex/katex.mjs');
  katex.render(tex, el, { displayMode, throwOnError: false });
}
