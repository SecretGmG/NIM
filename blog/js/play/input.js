// Mouse, touch, wheel and keyboard on the play page, passed to the studio
// as they come. What a press or a key does is decided by the studio
// (crates/nim_studio/src/gesture.rs and app.rs); this file only translates
// browser events into its calls, and handles two fingers (zoom and pan).

const typing = (target) => target.closest?.('input, select, textarea');

/**
 * @param {object} options
 * @param {object} options.studio        the engine's Studio
 * @param {object} options.view          the BoardView (its element and local())
 * @param {() => number} options.clock   the page's clock in seconds
 * @param {() => void} options.changed   called after every change
 * @param {(effect: string) => void} options.effect   "save" or "open", asked for by a key
 */
export function listen({ studio, view, clock, changed, effect }) {
  const el = view.el;
  const pointers = new Map(); // pointerId -> [x, y] in board pixels
  let pinch; // { distance, mid } while two fingers are down
  let ignored = new Set(); // fingers left over from a pinch, until they lift

  const twoFingers = () => {
    const [[ax, ay], [bx, by]] = [...pointers.values()];
    return { distance: Math.hypot(bx - ax, by - ay) || 1, mid: [(ax + bx) / 2, (ay + by) / 2] };
  };

  el.addEventListener('pointerdown', (event) => {
    el.focus({ preventScroll: true });
    const at = view.local(event.clientX, event.clientY);
    pointers.set(event.pointerId, at);
    el.setPointerCapture?.(event.pointerId);
    if (pointers.size === 2) {
      // A second finger: zoom and pan; whatever the first one started is undone.
      studio.pointerCancel(clock());
      pinch = twoFingers();
      changed();
      return;
    }
    if (pointers.size > 2) return;
    event.preventDefault();
    studio.pointerDown(clock(), at[0], at[1], event.button, event.shiftKey, event.pointerType !== 'mouse');
    changed();
  });

  el.addEventListener('pointermove', (event) => {
    const at = view.local(event.clientX, event.clientY);
    const touch = event.pointerType !== 'mouse';
    if (!pointers.has(event.pointerId)) {
      // A mouse moving over the board: for hover marks and the cursor.
      if (!touch) {
        studio.pointerMove(clock(), at[0], at[1], event.shiftKey, false);
        changed();
      }
      return;
    }
    pointers.set(event.pointerId, at);
    if (pinch && pointers.size >= 2) {
      const next = twoFingers();
      studio.zoom(next.mid[0], next.mid[1], next.distance / pinch.distance);
      studio.pan(next.mid[0] - pinch.mid[0], next.mid[1] - pinch.mid[1]);
      pinch = next;
      changed();
      return;
    }
    if (ignored.has(event.pointerId)) return;
    studio.pointerMove(clock(), at[0], at[1], event.shiftKey, touch);
    changed();
  });

  const end = (event, cancelled) => {
    if (!pointers.has(event.pointerId)) return;
    pointers.delete(event.pointerId);
    if (pinch) {
      if (pointers.size < 2) {
        pinch = undefined;
        ignored = new Set(pointers.keys());
      }
      return;
    }
    if (ignored.delete(event.pointerId)) return;
    const at = view.local(event.clientX, event.clientY);
    if (cancelled) studio.pointerCancel(clock());
    else studio.pointerUp(clock(), at[0], at[1], event.button);
    changed();
  };
  el.addEventListener('pointerup', (event) => end(event, false));
  el.addEventListener('pointercancel', (event) => end(event, true));
  el.addEventListener('pointerleave', (event) => {
    if (event.pointerType === 'mouse') {
      studio.pointerLeave();
      changed();
    }
  });
  el.addEventListener('contextmenu', (event) => event.preventDefault());

  el.addEventListener('wheel', (event) => {
    event.preventDefault();
    const [x, y] = view.local(event.clientX, event.clientY);
    if (event.ctrlKey || event.deltaMode !== 0 || Math.abs(event.deltaX) < 1e-6) {
      // The wheel (or a trackpad pinch, which arrives with ctrlKey) zooms.
      const delta = event.deltaMode === 1 ? event.deltaY * 16 : event.deltaY;
      studio.zoom(x, y, Math.exp(-delta * (event.ctrlKey ? 0.01 : 0.0015)));
    } else {
      // Two-finger scrolling on a trackpad pans.
      studio.pan(-event.deltaX, -event.deltaY);
    }
    changed();
  }, { passive: false });

  document.addEventListener('keydown', (event) => {
    if (typing(event.target)) return;
    const onButton = !!event.target.closest?.('button, a, summary');
    const result = studio.key(clock(), event.key, event.ctrlKey || event.metaKey, event.shiftKey, event.altKey, event.target === el, onButton);
    if (!result) return;
    event.preventDefault();
    if (result !== 'done') effect(result);
    changed();
  });
}
