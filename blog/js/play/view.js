// The board on the play page: an SVG that fills its box, with a camera
// (zoom and pan), hit testing, and raw pointer gestures. It looks like the
// article's BoardView (same CSS classes and sizes) but draws any board the
// reader makes, at any zoom. What a press or a drag does is decided by the
// page (main.js) through the handlers:
//
//   view.handlers = {
//     click(press),            // a press that did not move; press = { world, hit, shift, button, touch }
//     dragStart(press),        // returns 'pan', 'gesture' or 'none'
//     dragMove(world, press),  // while a 'gesture' drag moves
//     dragEnd(world, press),
//     cancel(),                // a gesture was abandoned (a second finger came)
//   };
//   view.render(scene);        // see #draw for what a scene holds

import { lineShape, outlineDistance, segmentDistance, shapeDistance, shapePath } from './shape.js';

const SVG = 'http://www.w3.org/2000/svg';
export const UNIT = 64; // drawing units between neighbouring dots, as in BoardView
const R = 17; // dot radius
const TRACK = 14; // line width
const MIN_SCALE = 0.04;
const MAX_SCALE = 6;
const LETTERS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ';

const svg = (tag, attributes = {}) => {
  const el = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attributes)) el.setAttribute(key, value);
  return el;
};

export class PlayView {
  constructor(parent) {
    this.handlers = {};
    this.camera = { s: 1, tx: 0, ty: 0 };
    this.el = svg('svg', { class: 'board play-board', tabindex: 0, role: 'application', 'aria-roledescription': 'board' });
    this.boil = svg('g', { class: 'boil' });
    this.world = svg('g', { class: 'camera' });
    this.layers = {};
    for (const name of ['tracks', 'preview', 'nodes', 'overlay']) {
      this.layers[name] = svg('g', { class: `layer-${name}` });
      this.world.append(this.layers[name]);
    }
    this.boil.append(this.world);
    this.el.append(this.boil);
    parent.append(this.el);
    this.nodes = new Map(); // id -> { g, letter }
    this.scene = undefined;
    this.#listen();
    new ResizeObserver(() => this.onResize?.()).observe(this.el);
  }

  // ---- camera ----

  get size() {
    const r = this.el.getBoundingClientRect();
    return { w: r.width, h: r.height, left: r.left, top: r.top };
  }

  #applyCamera() {
    const { s, tx, ty } = this.camera;
    this.world.setAttribute('transform', `matrix(${s} 0 0 ${s} ${tx} ${ty})`);
    this.onCamera?.();
  }

  /** Board units at a point of the screen (clientX, clientY). */
  toWorld(clientX, clientY) {
    const { left, top } = this.size;
    const { s, tx, ty } = this.camera;
    return [(clientX - left - tx) / s / UNIT, (clientY - top - ty) / s / UNIT];
  }

  /** Board units per screen pixel. */
  get unitsPerPixel() {
    return 1 / (this.camera.s * UNIT);
  }

  /** Frames the dots in `bounds` ({ x0, y0, x1, y1 } in board units), leaving `padding` screen pixels around them. */
  fit(bounds, { top = 0, bottom = 0, padding = 36 } = {}) {
    const { w, h } = this.size;
    if (w === 0 || h === 0) return;
    const b = bounds ?? { x0: -2, y0: -2, x1: 2, y1: 2 };
    const pad = R + 8;
    const bw = (b.x1 - b.x0) * UNIT + 2 * pad;
    const bh = (b.y1 - b.y0) * UNIT + 2 * pad;
    const s = Math.min(1.4, Math.max(MIN_SCALE, Math.min((w - 2 * padding) / bw, (h - top - bottom - 2 * padding) / bh)));
    const cx = ((b.x0 + b.x1) / 2) * UNIT;
    const cy = ((b.y0 + b.y1) / 2) * UNIT;
    this.camera = { s, tx: w / 2 - cx * s, ty: top + (h - top - bottom) / 2 - cy * s };
    this.#applyCamera();
  }

  /** Zooms by `factor` keeping the screen point (x, y) (relative to the board) in place. */
  zoom(factor, x = this.size.w / 2, y = this.size.h / 2) {
    const { s, tx, ty } = this.camera;
    const next = Math.min(MAX_SCALE, Math.max(MIN_SCALE, s * factor));
    const k = next / s;
    this.camera = { s: next, tx: x - (x - tx) * k, ty: y - (y - ty) * k };
    this.#applyCamera();
  }

  pan(dx, dy) {
    this.camera = { ...this.camera, tx: this.camera.tx + dx, ty: this.camera.ty + dy };
    this.#applyCamera();
  }

  // ---- hit testing ----

  /** The live dot nearest to `world` within reach, preferring the closest. */
  dotAt([x, y]) {
    const reach = Math.max(0.42, 22 * this.unitsPerPixel);
    let best;
    let bestDistance = reach;
    for (const d of this.scene?.board.dots ?? []) {
      if (!this.scene.live(d.id)) continue;
      const distance = Math.hypot(d.x - x, d.y - y);
      if (distance <= bestDistance) [best, bestDistance] = [d.id, distance];
    }
    return best;
  }

  /** The line drawn nearest to `world`. While drawing only its outline counts, so dots can be added inside a loop. */
  lineAt(world) {
    const tolerance = Math.max(0.18, 12 * this.unitsPerPixel);
    let best;
    let bestDistance = tolerance;
    (this.scene?.shapes ?? []).forEach((shape, index) => {
      if (!shape.live) return;
      const distance = this.scene.mode === 'play' ? shapeDistance(shape.live, world) : outlineDistance(shape.live, world);
      if (distance <= bestDistance) [best, bestDistance] = [index, distance];
    });
    return best;
  }

  /** What lies at `world`: { type: 'dot', id } | { type: 'line', index } | { type: 'empty' }. Dots win over lines. */
  hit(world) {
    const id = this.dotAt(world);
    if (id !== undefined) return { type: 'dot', id };
    const index = this.lineAt(world);
    if (index !== undefined) return { type: 'line', index };
    return { type: 'empty' };
  }

  /** The live dots near the segment from `a` to `b` (board units), nearest to `a` first. */
  crossed(a, b) {
    const reach = Math.max(0.35, 16 * this.unitsPerPixel);
    return (this.scene?.board.dots ?? [])
      .filter((d) => this.scene.live(d.id) && segmentDistance([d.x, d.y], a, b) <= reach)
      .sort((p, q) => Math.hypot(p.x - a[0], p.y - a[1]) - Math.hypot(q.x - a[0], q.y - a[1]))
      .map((d) => d.id);
  }

  // ---- drawing ----

  /**
   * Draws a scene:
   *   board, mode, live(id),
   *   selected: Set, selectedLine: index | null, rings: Set, dim: bool,
   *   marks: Map id -> [class, …], letters: Map id -> text, focus: id,
   *   stroke: { ids, cursor } (a line being drawn), marquee: { a, b }.
   */
  render(scene) {
    const at = (d) => [d.x * UNIT, d.y * UNIT];
    const byId = new Map(scene.board.dots.map((d) => [d.id, d]));
    // Line shapes in board units, for drawing and hit testing.
    scene.shapes = scene.board.lines.map((line) => {
      const points = line.map((id) => byId.get(id)).map((d) => [d.x, d.y]);
      const livePoints = line.filter((id) => scene.live(id)).map((id) => byId.get(id)).map((d) => [d.x, d.y]);
      return { full: lineShape(points), live: livePoints.length ? lineShape(livePoints) : undefined };
    });
    this.scene = scene;
    const scaled = (shape) => shape && { ...shape, points: shape.points.map(([x, y]) => [x * UNIT, y * UNIT]) };

    // Lines: the whole line faint, and the stretch through dots in play.
    const tracks = [];
    scene.shapes.forEach((shape, i) => {
      tracks.push(svg('path', { class: 'track', d: shapePath(scaled(shape.full)), 'stroke-width': TRACK }));
      if (shape.live && shape.live.points.length > 1) {
        const chosen = scene.selectedLine === i;
        tracks.push(svg('path', { class: `track live${chosen ? ' chosen picked-line' : ''}`, d: shapePath(scaled(shape.live)), 'stroke-width': TRACK }));
      }
    });
    this.layers.tracks.replaceChildren(...tracks);

    // Dots, kept between renders so a drag stays smooth.
    const seen = new Set();
    for (const d of scene.board.dots) {
      seen.add(d.id);
      let node = this.nodes.get(d.id);
      if (!node) {
        const g = svg('g', { class: 'node', 'data-id': d.id });
        const letter = svg('text', { class: 'label' });
        g.append(svg('circle', { class: 'ring', r: R + 6 }), svg('circle', { class: 'dot', r: R }), letter);
        node = { g, letter };
        this.nodes.set(d.id, node);
        this.layers.nodes.append(g);
      }
      const [x, y] = at(d);
      node.g.setAttribute('transform', `translate(${x} ${y})`);
      const live = scene.live(d.id);
      const classes = ['node'];
      if (!live) classes.push('taken');
      if (scene.selected.has(d.id)) classes.push('selected');
      if (live && scene.rings.has(d.id)) classes.push('can-add');
      if (live && scene.dim && !scene.selected.has(d.id) && !scene.rings.has(d.id)) classes.push('blocked');
      if (scene.focus === d.id) classes.push('focus');
      classes.push(...(scene.marks.get(d.id) ?? []));
      node.g.setAttribute('class', classes.join(' '));
      node.letter.textContent = scene.letters.get(d.id) ?? '';
    }
    for (const [id, node] of this.nodes) {
      if (!seen.has(id)) {
        node.g.remove();
        this.nodes.delete(id);
      }
    }

    // A line being drawn, and the selection box.
    const preview = [];
    if (scene.stroke) {
      const points = scene.stroke.ids.map((id) => byId.get(id)).filter(Boolean).map(at);
      points.push([scene.stroke.cursor[0] * UNIT, scene.stroke.cursor[1] * UNIT]);
      preview.push(svg('path', { class: 'stroke-preview', d: `M${points.map(([x, y]) => `${x} ${y}`).join('L')}`, 'stroke-width': TRACK }));
    }
    this.layers.preview.replaceChildren(...preview);
    const overlay = [];
    if (scene.marquee) {
      const [[ax, ay], [bx, by]] = [scene.marquee.a, scene.marquee.b].map(([x, y]) => [x * UNIT, y * UNIT]);
      overlay.push(svg('rect', { class: 'marquee', x: Math.min(ax, bx), y: Math.min(ay, by), width: Math.abs(bx - ax), height: Math.abs(by - ay) }));
    }
    this.layers.overlay.replaceChildren(...overlay);
  }

  /** Letters for pieces: A, B, …, Z, then AA? Never needed past 128 dots; plain numbers after Z. */
  static letter(i) {
    return i < LETTERS.length ? LETTERS[i] : String(i + 1);
  }

  /** The screen position (relative to the board) of a dot, for keeping the keyboard cursor in view. */
  screenOf(d) {
    const { s, tx, ty } = this.camera;
    return [d.x * UNIT * s + tx, d.y * UNIT * s + ty];
  }

  // ---- pointers ----

  #listen() {
    const pointers = new Map(); // pointerId -> [clientX, clientY]
    let press; // the single-pointer gesture
    let pinch; // { distance, mid, camera }
    const local = (x, y) => [x - this.size.left, y - this.size.top];

    const startPinch = () => {
      const [[ax, ay], [bx, by]] = [...pointers.values()];
      pinch = { distance: Math.hypot(bx - ax, by - ay) || 1, mid: local((ax + bx) / 2, (ay + by) / 2), camera: { ...this.camera } };
      this.el.classList.add('moving');
    };

    this.el.addEventListener('pointerdown', (event) => {
      this.el.focus({ preventScroll: true });
      this.el.classList.remove('kbd');
      pointers.set(event.pointerId, [event.clientX, event.clientY]);
      this.el.setPointerCapture?.(event.pointerId);
      if (pointers.size === 2) {
        // A second finger: zoom and pan; abandon what the first one started.
        if (press?.state === 'gesture') this.handlers.cancel?.();
        press = undefined;
        startPinch();
        return;
      }
      if (pointers.size > 2) return;
      event.preventDefault();
      const world = this.toWorld(event.clientX, event.clientY);
      press = {
        id: event.pointerId,
        origin: [event.clientX, event.clientY],
        last: [event.clientX, event.clientY],
        world,
        hit: this.hit(world),
        shift: event.shiftKey,
        button: event.button,
        touch: event.pointerType !== 'mouse',
        state: 'press',
      };
      if (event.button === 0) {
        const kind = this.handlers.pressStart?.(press);
        if (kind === 'gesture') press.state = 'gesture';
      }
    });

    this.el.addEventListener('pointermove', (event) => {
      if (!pointers.has(event.pointerId)) {
        if (event.pointerType === 'mouse') this.handlers.hover?.(this.hit(this.toWorld(event.clientX, event.clientY)));
        return;
      }
      pointers.set(event.pointerId, [event.clientX, event.clientY]);
      if (pinch && pointers.size >= 2) {
        const [[ax, ay], [bx, by]] = [...pointers.values()];
        const distance = Math.hypot(bx - ax, by - ay) || 1;
        const mid = local((ax + bx) / 2, (ay + by) / 2);
        const s = Math.min(MAX_SCALE, Math.max(MIN_SCALE, pinch.camera.s * (distance / pinch.distance)));
        // Keep the board point under the first midpoint under the fingers.
        const wx = (pinch.mid[0] - pinch.camera.tx) / pinch.camera.s;
        const wy = (pinch.mid[1] - pinch.camera.ty) / pinch.camera.s;
        this.camera = { s, tx: mid[0] - wx * s, ty: mid[1] - wy * s };
        this.#applyCamera();
        return;
      }
      if (!press || press.id !== event.pointerId) return;
      const [x, y] = [event.clientX, event.clientY];
      const threshold = press.touch ? 8 : 4;
      if (press.state === 'press' && Math.hypot(x - press.origin[0], y - press.origin[1]) > threshold) {
        const kind = press.button === 0 ? this.handlers.dragStart?.(press) : 'pan';
        press.state = kind ?? 'none';
        if (press.state === 'pan') this.el.classList.add('moving');
      }
      if (press.state === 'pan') this.pan(x - press.last[0], y - press.last[1]);
      else if (press.state === 'gesture') this.handlers.dragMove?.(this.toWorld(x, y), press);
      press.last = [x, y];
    });

    const end = (event, cancelled) => {
      pointers.delete(event.pointerId);
      if (pinch) {
        if (pointers.size < 2) {
          pinch = undefined;
          this.el.classList.remove('moving');
        }
        return;
      }
      if (!press || press.id !== event.pointerId) return;
      const done = press;
      press = undefined;
      this.el.classList.remove('moving');
      if (cancelled) {
        if (done.state === 'gesture') this.handlers.cancel?.();
      } else if (done.state === 'press') {
        if (done.button === 0) this.handlers.pressEnd?.(done);
        this.handlers.click?.(done);
      } else if (done.state === 'gesture') {
        this.handlers.dragEnd?.(this.toWorld(event.clientX, event.clientY), done);
      }
    };
    this.el.addEventListener('pointerup', (event) => end(event, false));
    this.el.addEventListener('pointercancel', (event) => end(event, true));
    this.el.addEventListener('contextmenu', (event) => event.preventDefault());
    this.el.addEventListener('pointerleave', () => this.handlers.hover?.({ type: 'empty' }));

    this.el.addEventListener('wheel', (event) => {
      event.preventDefault();
      const [x, y] = local(event.clientX, event.clientY);
      if (event.ctrlKey || event.deltaMode !== 0 || Math.abs(event.deltaX) < 1e-6) {
        // The wheel (or a trackpad pinch, which arrives with ctrlKey) zooms.
        const delta = event.deltaMode === 1 ? event.deltaY * 16 : event.deltaY;
        this.zoom(Math.exp(-delta * (event.ctrlKey ? 0.01 : 0.0015)), x, y);
      } else {
        // Two-finger scrolling on a trackpad pans.
        this.pan(-event.deltaX, -event.deltaY);
      }
    }, { passive: false });
  }
}
