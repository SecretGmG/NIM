// The animated background behind the board in NIM Studio: Newton basins,
// drawn by one WebGL 2 fragment shader.
//
// The dots in play are the roots of a polynomial. Each point of the plane is
// coloured by the root that Newton's method reaches from there, in one of
// four dark tints taken in turn, and shaded in three ordered-dither bands
// from a dim tint near the roots to the full tint along basin boundaries.
// The roots orbit their dots slowly (one turn in 24 seconds, 3 px out), in
// steps of 12 frames per second, and the field is drawn at one texel per
// 3 CSS pixels into a small canvas that CSS scales up without smoothing.
//
//   const background = createBackground(canvas, { onFallback });
//   background.supported           // false without WebGL 2: it then does nothing
//   background.setMode('newton');  // or 'none': clears the canvas and stops all work
//   background.setRoots(points);   // [[x, y] or [x, y, id], …] in CSS pixels of the canvas
//   background.resize();           // the canvas changed size (also noticed on its own)
//   background.destroy();
//
// `id`, when given, is a stable number per dot that keeps each orbit's phase
// when other dots are removed (the page passes the dot's id); without
// it the position in the list is used. Colours come from the CSS variables
// --ground and --basin-* of css/theme.css.
//
// Cost: it draws only while the mode is 'newton', there are roots, the page
// is visible and the canvas is on screen, at 12 frames per second, plus one
// frame per change. With prefers-reduced-motion it draws one still frame per
// change. It times its first frames (and again after each change of size or
// number of roots); if they are slow it renders fewer, larger texels, and if
// even 12 px texels are too slow it switches itself to 'none' and calls
// `onFallback('slow')`. A lost WebGL context that is not restored within a
// few seconds, or cannot be set up again, ends in 'none' and
// `onFallback('context-lost')`. By default it refuses software WebGL
// (failIfMajorPerformanceCaveat), so `supported` is false there; pass
// `{ software: true }` to allow it (for tests in headless browsers), and
// `{ adaptive: false }` to keep the full resolution whatever it costs.
//
// The canvas must get its size from CSS (for example `position: absolute;
// inset: 0; width: 100%; height: 100%`): its drawing buffer is set to the
// small texel grid and scaled up with `image-rendering: pixelated`.

/** Frames per second of the animation. */
export const FPS = 12;
/** CSS pixels per texel. */
export const PIXEL = 3;
/** Most roots the shader takes; further points are ignored. */
export const MAX_ROOTS = 128;
/** Texels times roots per frame at full quality. */
export const BUDGET = 8_000_000;
/** Largest texel the page falls back to before giving up, in CSS pixels. */
export const MAX_PIXEL = 12;
/** Radius of each root's orbit around its dot, in CSS pixels. */
export const ORBIT_RADIUS = 3;
/** Seconds per orbit. */
export const ORBIT_SECONDS = 24;
/** The CSS variables of the four basin tints, in the order roots take them. */
export const BASIN_VARIABLES = ['--basin-plum', '--basin-navy', '--basin-pine', '--basin-umber'];

/** Milliseconds a frame may take before the resolution is lowered. */
const TARGET_MS = 16;
/** Frames timed after each change. */
const SAMPLES = 3;
/** Seconds to wait for a lost context to come back. */
const RESTORE_SECONDS = 4;

/**
 * Texels to draw for a canvas of `width` × `height` CSS pixels and `count`
 * roots: one per PIXEL pixels in the canvas's shape, fewer for many roots
 * (BUDGET), times `quality` (a factor on the number of texels, at most 1),
 * at least 1 × 1.
 */
export function resolution(count, width, height, quality = 1) {
  if (!(width > 0 && height > 0)) return [1, 1];
  let x = width / PIXEL;
  let y = height / PIXEL;
  const scale = Math.sqrt(Math.min(1, BUDGET / (x * y) / Math.max(1, count)) * Math.min(1, quality));
  x *= scale;
  y *= scale;
  return [Math.max(1, Math.round(x)), Math.max(1, Math.round(y))];
}

/** The lowest `quality` allowed: texels of MAX_PIXEL CSS pixels. */
export const MIN_QUALITY = (PIXEL / MAX_PIXEL) ** 2;

/**
 * Where each root is at `seconds`: on a circle of ORBIT_RADIUS around its
 * point, the phases staggered by the golden angle of the point's id (or
 * index) so that neighbouring roots never move in step. Writes x, y pairs
 * into `out` (a Float32Array of 2 × MAX_ROOTS) and returns how many roots
 * it wrote.
 */
export function packRoots(points, seconds, out = new Float32Array(2 * MAX_ROOTS)) {
  const count = Math.min(points.length, MAX_ROOTS);
  for (let i = 0; i < count; i++) {
    const [x, y, id = i] = points[i];
    const angle = (seconds * 2 * Math.PI) / ORBIT_SECONDS + id * 2.399963;
    out[2 * i] = x + ORBIT_RADIUS * Math.cos(angle);
    out[2 * i + 1] = y + ORBIT_RADIUS * Math.sin(angle);
  }
  out.fill(0, 2 * count);
  return count;
}

/**
 * A CSS colour as [r, g, b] in 0..1 (sRGB), for the forms getComputedStyle
 * gives back for a custom property: `#rgb`, `#rrggbb`, `#rrggbbaa`, and
 * `rgb()`/`rgba()` with commas or spaces. Returns null for anything else.
 */
export function parseColour(text) {
  const s = String(text).trim().toLowerCase();
  let m = /^#([0-9a-f]{3,8})$/.exec(s);
  if (m) {
    let h = m[1];
    if (h.length === 3 || h.length === 4) h = [...h].map((c) => c + c).join('');
    if (h.length !== 6 && h.length !== 8) return null;
    return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16) / 255);
  }
  m = /^rgba?\(\s*([^)]*)\)$/.exec(s);
  if (m) {
    const parts = m[1].split(/[\s,/]+/).filter(Boolean).slice(0, 3);
    if (parts.length < 3) return null;
    const values = parts.map((p) => (p.endsWith('%') ? (parseFloat(p) / 100) * 255 : parseFloat(p)));
    if (values.some((v) => !Number.isFinite(v))) return null;
    return values.map((v) => Math.min(255, Math.max(0, v)) / 255);
  }
  return null;
}

const VERTEX = `#version 300 es
void main() {
  // One triangle over the whole canvas.
  vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}`;

const FRAGMENT = `#version 300 es
precision highp float;
precision highp int;

uniform vec2 u_resolution;   // texels
uniform vec2 u_size;         // CSS pixels
uniform int u_count;
uniform vec4 u_roots[${MAX_ROOTS / 2}]; // two roots per vec4, CSS pixels
uniform vec3 u_ground;
uniform vec3 u_basins[4];
out vec4 colour;

vec2 root(int i) {
  vec4 pair = u_roots[i >> 1];
  return (i & 1) == 0 ? pair.xy : pair.zw;
}

// The basin in x (-1 if Newton's method does not settle) and in y how
// slowly it converges, from 0 near a root towards 1 at basin boundaries.
vec2 newton(vec2 point) {
  vec2 z = point;
  int index = 0;
  for (int k = 0; k < 40; k++) {
    // P'/P = sum 1/(z-r). Conjugation cancels in the second reciprocal.
    vec2 sum = vec2(0.0);
    float nearest = 1e30;
    for (int i = 0; i < ${MAX_ROOTS}; i++) {
      if (i >= u_count) break;
      vec2 d = z - root(i);
      float r2 = dot(d, d);
      if (r2 < nearest) {
        nearest = r2;
        index = i;
      }
      sum += d / max(r2, 1e-12);
    }
    if (nearest < 0.25) {
      float t = float(k) + sqrt(nearest);
      return vec2(float(index % 4), clamp((t - 2.0) / 12.0, 0.0, 1.0));
    }
    float norm = dot(sum, sum);
    if (norm < 1e-16) break;
    z -= sum / norm;
  }
  // Avoid flashing between arbitrary basin colours near critical points.
  return vec2(-1.0, 0.0);
}

// A 4x4 Bayer matrix, as thresholds 0..15.
const float bayer[16] = float[16](
  0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.
);
const float bands = 3.0;

void main() {
  // Texels counted from the top left.
  ivec2 texel = ivec2(int(gl_FragCoord.x), int(u_resolution.y) - 1 - int(gl_FragCoord.y));
  vec2 point = (vec2(texel) + 0.5) * (u_size / u_resolution);
  vec2 value = newton(point);
  vec3 rgb = u_ground;
  if (value.x >= 0.0) {
    // Ordered dither between a few bands, from a dim tint near the roots
    // to the full tint along basin boundaries.
    float threshold = (bayer[(texel.y & 3) * 4 + (texel.x & 3)] + 0.5) / 16.0;
    float band = min(floor(value.y * bands + threshold), bands) / bands;
    rgb = mix(u_ground, u_basins[int(value.x)], 0.25 + 0.75 * band);
  }
  colour = vec4(rgb, 1.0);
}`;

/** Creates the background on `canvas`; see the top of this file. */
export function createBackground(canvas, options = {}) {
  const attributes = {
    alpha: true,
    premultipliedAlpha: true,
    antialias: false,
    depth: false,
    stencil: false,
    preserveDrawingBuffer: false,
    powerPreference: 'low-power',
    failIfMajorPerformanceCaveat: !options.software,
  };
  let gl = null;
  try {
    gl = canvas.getContext('webgl2', attributes);
  } catch {
    gl = null;
  }

  let mode = 'none';
  let points = [];
  let program = null;
  let vao = null;
  let uniforms = null;
  let lost = false;
  let destroyed = false;
  let restoreTimer = 0;
  let tickTimer = 0;
  let frameRequest = 0;
  let onScreen = true;
  let width = 0;
  let height = 0;
  let quality = 1;
  let frameMs = NaN;
  let samples = [];
  let sampleKey = '';
  let palette = null;
  const rootData = new Float32Array(2 * MAX_ROOTS);
  const pixel = new Uint8Array(4);
  const start = performance.now();
  const motion = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : null;
  let warm = false; // the shader has run once since it was set up
  let shownStep = -1; // the animation step on the canvas
  let dirty = true; // something changed since then
  let scratch = null; // a 2D context that normalises CSS colours

  const api = {
    supported: false,
    onFallback: options.onFallback ?? null,
    get mode() { return mode; },
    /** Texels drawn and the median of the last timed frames, for a readout. */
    get stats() { return { width: canvas.width, height: canvas.height, quality, frameMs, roots: points.length }; },
    setMode() {},
    setRoots() {},
    resize() {},
    destroy() {},
  };
  if (!gl) return api;

  if (!setUp()) return api;
  api.supported = true;
  canvas.style.imageRendering = 'pixelated';

  function setUp() {
    const compile = (type, source) => {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS) && !gl.isContextLost()) {
        console.warn('background shader:', gl.getShaderInfoLog(shader));
      }
      return shader;
    };
    const vertex = compile(gl.VERTEX_SHADER, VERTEX);
    const fragment = compile(gl.FRAGMENT_SHADER, FRAGMENT);
    program = gl.createProgram();
    gl.attachShader(program, vertex);
    gl.attachShader(program, fragment);
    gl.linkProgram(program);
    gl.deleteShader(vertex);
    gl.deleteShader(fragment);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      if (!gl.isContextLost()) console.warn('background program:', gl.getProgramInfoLog(program));
      program = null;
      return false;
    }
    vao = gl.createVertexArray();
    warm = false;
    const at = (name) => gl.getUniformLocation(program, name);
    uniforms = {
      resolution: at('u_resolution'),
      size: at('u_size'),
      count: at('u_count'),
      roots: at('u_roots'),
      ground: at('u_ground'),
      basins: at('u_basins'),
    };
    gl.disable(gl.BLEND);
    gl.disable(gl.DITHER);
    return true;
  }

  function readPalette() {
    const style = getComputedStyle(canvas);
    const read = (name) => {
      const value = style.getPropertyValue(name);
      const rgb = parseColour(value) ?? normalise(value);
      if (!rgb) console.warn(`background: ${name} is not a colour (${JSON.stringify(value)})`);
      return rgb ?? [0, 0, 0];
    };
    palette = {
      ground: read('--ground'),
      basins: new Float32Array(BASIN_VARIABLES.flatMap(read)),
    };
  }

  // Any other CSS colour, through a 2D canvas, which writes it as #rrggbb or rgba().
  function normalise(value) {
    if (!value.trim()) return null;
    try {
      scratch ??= document.createElement('canvas').getContext('2d');
      scratch.fillStyle = '#000';
      scratch.fillStyle = value.trim();
      return parseColour(scratch.fillStyle);
    } catch {
      return null;
    }
  }

  function active() {
    return mode === 'newton' && !lost && !destroyed && program && !document.hidden && onScreen;
  }

  // Size the canvas's drawing buffer for the current number of roots.
  function fit() {
    const w = canvas.clientWidth;
    const h = canvas.clientHeight;
    const changed = w !== width || h !== height;
    width = w;
    height = h;
    const [x, y] = resolution(points.length, width, height, quality);
    if (canvas.width !== x || canvas.height !== y) {
      canvas.width = x;
      canvas.height = y;
    }
    // Time a few frames again whenever the work per frame changes.
    const key = `${x}x${y}x${Math.min(points.length, MAX_ROOTS)}`;
    if (key !== sampleKey || changed) {
      sampleKey = key;
      samples = [];
    }
  }

  function clear() {
    if (lost || destroyed) return;
    if (canvas.width !== 1 || canvas.height !== 1) {
      canvas.width = 1;
      canvas.height = 1;
    }
    gl.viewport(0, 0, 1, 1);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    sampleKey = '';
  }

  function draw(seconds) {
    if (!points.length || !(canvas.clientWidth > 0 && canvas.clientHeight > 0)) {
      clear();
      return;
    }
    fit();
    palette ?? readPalette();
    const count = packRoots(points, seconds, rootData);
    const timing = samples.length < SAMPLES;
    const begin = performance.now();
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.useProgram(program);
    gl.bindVertexArray(vao);
    gl.uniform2f(uniforms.resolution, canvas.width, canvas.height);
    gl.uniform2f(uniforms.size, width, height);
    gl.uniform1i(uniforms.count, count);
    gl.uniform4fv(uniforms.roots, rootData);
    gl.uniform3fv(uniforms.ground, palette.ground);
    gl.uniform3fv(uniforms.basins, palette.basins);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindVertexArray(null);
    if (timing) {
      // Reading one pixel waits for the frame to finish. The first frame
      // after setting up also compiles the shader, so it is not counted.
      gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
      if (warm) {
        samples.push(performance.now() - begin);
        adapt();
      }
      warm = true;
    }
  }

  // Lower the resolution while the timed frames are too slow; give up below MIN_QUALITY.
  function adapt() {
    const worst = Math.max(...samples);
    const sorted = [...samples].sort((a, b) => a - b);
    frameMs = sorted[Math.floor(sorted.length / 2)];
    // One very slow frame is enough to act on.
    if (options.adaptive === false) return;
    const ms = worst > 8 * TARGET_MS ? worst : samples.length === SAMPLES ? frameMs : 0;
    if (ms > TARGET_MS) {
      if (quality <= MIN_QUALITY) {
        fallback('slow');
        return;
      }
      quality = Math.max(MIN_QUALITY, quality * Math.max(0.2, (0.8 * TARGET_MS) / ms));
      samples = [];
    } else if (ms > 0 && quality < 1 && ms < TARGET_MS / 4) {
      quality = Math.min(1, quality * 2);
      samples = [];
    }
  }

  function fallback(reason) {
    if (mode === 'none') return;
    setMode('none');
    try {
      api.onFallback?.(reason);
    } catch (error) {
      console.error(error);
    }
  }

  // Draw on the next display frame (edits show at once), then keep the beat.
  function request() {
    dirty = true;
    if (frameRequest || !active()) return;
    frameRequest = requestAnimationFrame(frame);
  }

  // The animation step (of 1 / FPS seconds) at the current time.
  function stepNow() {
    return Math.floor(((performance.now() - start) / 1000) * FPS);
  }

  function frame() {
    frameRequest = 0;
    if (!active()) return;
    const still = motion?.matches;
    const step = still ? 0 : Math.max(stepNow(), shownStep);
    // A timer that fired a little early finds the step already shown.
    if (step !== shownStep || dirty) {
      draw(step / FPS);
      shownStep = step;
      dirty = false;
    }
    if (!still && points.length) tick();
  }

  // Wake up for the next step.
  function tick() {
    clearTimeout(tickTimer);
    tickTimer = 0;
    if (!active()) return;
    const next = ((Math.max(stepNow(), shownStep) + 1) * 1000) / FPS;
    const wait = Math.max(1, next - (performance.now() - start) + 1);
    tickTimer = setTimeout(() => {
      tickTimer = 0;
      if (!frameRequest && active()) frameRequest = requestAnimationFrame(frame);
    }, wait);
  }

  function stop() {
    clearTimeout(tickTimer);
    tickTimer = 0;
    if (frameRequest) cancelAnimationFrame(frameRequest);
    frameRequest = 0;
  }

  function setMode(next) {
    if (destroyed) return;
    if (next !== 'newton' && next !== 'none') throw new Error(`unknown background mode ${next}`);
    if (next === mode) return;
    mode = next;
    if (mode === 'none') {
      stop();
      clear();
    } else {
      palette = null;
      quality = 1;
      samples = [];
      sampleKey = '';
      request();
    }
  }

  function setRoots(list) {
    if (destroyed) return;
    points = Array.from(list ?? [], (p) => [+p[0], +p[1], ...(p.length > 2 ? [+p[2]] : [])]);
    if (mode === 'newton') {
      if (!points.length) clear();
      request();
    }
  }

  function resize() {
    if (destroyed) return;
    palette = null;
    if (mode === 'newton') request();
  }

  const onVisibility = () => (document.hidden ? stop() : request());
  document.addEventListener('visibilitychange', onVisibility);
  const intersection = typeof IntersectionObserver === 'function'
    ? new IntersectionObserver((entries) => {
      onScreen = entries[entries.length - 1].isIntersecting;
      if (onScreen) request();
      else stop();
    })
    : null;
  intersection?.observe(canvas);
  const sizes = typeof ResizeObserver === 'function' ? new ResizeObserver(() => resize()) : null;
  sizes?.observe(canvas);
  const onMotion = () => request();
  motion?.addEventListener?.('change', onMotion);

  const onLost = (event) => {
    event.preventDefault();
    lost = true;
    stop();
    program = null;
    clearTimeout(restoreTimer);
    restoreTimer = setTimeout(() => {
      if (lost) fallback('context-lost');
    }, RESTORE_SECONDS * 1000);
  };
  const onRestored = () => {
    lost = false;
    clearTimeout(restoreTimer);
    if (!setUp()) {
      fallback('context-lost');
      return;
    }
    sampleKey = '';
    if (mode === 'newton') request();
    else clear();
  };
  canvas.addEventListener('webglcontextlost', onLost);
  canvas.addEventListener('webglcontextrestored', onRestored);

  function destroy() {
    if (destroyed) return;
    stop();
    if (!lost) {
      clear();
      if (program) gl.deleteProgram(program);
      if (vao) gl.deleteVertexArray(vao);
    }
    destroyed = true;
    program = null;
    clearTimeout(restoreTimer);
    document.removeEventListener('visibilitychange', onVisibility);
    intersection?.disconnect();
    sizes?.disconnect();
    motion?.removeEventListener?.('change', onMotion);
    canvas.removeEventListener('webglcontextlost', onLost);
    canvas.removeEventListener('webglcontextrestored', onRestored);
  }

  Object.assign(api, { setMode, setRoots, resize, destroy });
  return api;
}
