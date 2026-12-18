// How a line is drawn through its dots, as in NIM Studio (model.rs,
// LineShape): dots roughly in a row get a path through them in order; dots
// spread out in two dimensions get their convex hull, a closed loop. Plain
// geometry, no DOM, so it runs under node too.

/** The shape through `points` ([[x, y], …]): { kind: 'dot' | 'path' | 'hull', points }. */
export function lineShape(points) {
  if (points.length === 0) return undefined;
  if (points.length === 1) return { kind: 'dot', points: [points[0]] };
  const path = orderAlongAxis(points).map((i) => points[i]);
  if (points.length === 2 || roughlyStraight(path)) return { kind: 'path', points: path };
  const hull = convexHull(points);
  // All points on top of each other or in a row after all: draw a path.
  if (hull.length < 3) return { kind: 'path', points: path };
  return { kind: 'hull', points: hull };
}

/** SVG path data for a shape. A single dot becomes a round cap. */
export function shapePath(shape) {
  if (!shape) return '';
  const [first, ...rest] = shape.points;
  const fmt = ([x, y]) => `${round(x)} ${round(y)}`;
  if (shape.kind === 'dot') return `M${fmt(first)}h0.001`;
  return `M${fmt(first)}${rest.map((p) => `L${fmt(p)}`).join('')}${shape.kind === 'hull' ? 'Z' : ''}`;
}

const round = (v) => Math.round(v * 1000) / 1000;

/** The segments of a shape (a hull's outline is closed). */
export function segments(shape) {
  const p = shape.points;
  if (shape.kind === 'dot') return [[p[0], p[0]]];
  const out = [];
  for (let i = 0; i + 1 < p.length; i++) out.push([p[i], p[i + 1]]);
  if (shape.kind === 'hull') out.push([p[p.length - 1], p[0]]);
  return out;
}

/** The distance from `pos` to the drawn outline or path. */
export function outlineDistance(shape, pos) {
  return Math.min(...segments(shape).map(([a, b]) => segmentDistance(pos, a, b)));
}

/** The distance from `pos` to the shape, zero inside a hull. */
export function shapeDistance(shape, pos) {
  if (shape.kind === 'hull' && inside(shape.points, pos)) return 0;
  return outlineDistance(shape, pos);
}

function inside(hull, [x, y]) {
  // The hull is anticlockwise in y-up coordinates, so clockwise on screen;
  // accept either orientation.
  let sign = 0;
  for (let i = 0; i < hull.length; i++) {
    const [ax, ay] = hull[i];
    const [bx, by] = hull[(i + 1) % hull.length];
    const c = Math.sign((bx - ax) * (y - ay) - (by - ay) * (x - ax));
    if (c === 0) continue;
    if (sign === 0) sign = c;
    else if (c !== sign) return false;
  }
  return true;
}

export function segmentDistance([px, py], [ax, ay], [bx, by]) {
  const [dx, dy] = [bx - ax, by - ay];
  const length2 = dx * dx + dy * dy;
  const t = length2 > 0 ? Math.min(1, Math.max(0, ((px - ax) * dx + (py - ay) * dy) / length2)) : 0;
  return Math.hypot(px - (ax + t * dx), py - (ay + t * dy));
}

/** Indices of `points` sorted by their projection on the direction of greatest spread. */
export function orderAlongAxis(points) {
  const [ux, uy] = principalAxis(points);
  const key = ([x, y]) => [x * ux + y * uy, x * uy - y * ux];
  return points
    .map((p, i) => [key(p), i])
    .sort(([a, i], [b, j]) => a[0] - b[0] || a[1] - b[1] || i - j)
    .map(([, i]) => i);
}

function principalAxis(points) {
  const n = points.length;
  const mx = points.reduce((s, [x]) => s + x, 0) / n;
  const my = points.reduce((s, [, y]) => s + y, 0) / n;
  let [xx, xy, yy] = [0, 0, 0];
  for (const [x, y] of points) {
    xx += (x - mx) ** 2;
    xy += (x - mx) * (y - my);
    yy += (y - my) ** 2;
  }
  if (xx + yy <= 1e-12) return [1, 0];
  const angle = 0.5 * Math.atan2(2 * xy, xx - yy);
  let [ux, uy] = [Math.cos(angle), Math.sin(angle)];
  // Prefer left to right, then top to bottom, for a stable order.
  if (ux < -1e-6 || (Math.abs(ux) <= 1e-6 && uy < 0)) [ux, uy] = [-ux, -uy];
  return [ux, uy];
}

/** Whether a path strays little from the straight segment between its ends. */
function roughlyStraight(path) {
  const a = path[0];
  const b = path[path.length - 1];
  const length = Math.hypot(b[0] - a[0], b[1] - a[1]);
  return path.every((p) => segmentDistance(p, a, b) <= 0.15 * length + 0.0125);
}

/** The convex hull of `points` (Andrew's monotone chain). */
export function convexHull(points) {
  const sorted = [...points]
    .sort((a, b) => a[0] - b[0] || a[1] - b[1])
    .filter((p, i, all) => i === 0 || p[0] !== all[i - 1][0] || p[1] !== all[i - 1][1]);
  if (sorted.length < 3) return sorted;
  const cross = (o, a, b) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const hull = [];
  for (const pass of [sorted, [...sorted].reverse()]) {
    const start = hull.length;
    for (const p of pass) {
      while (hull.length >= start + 2 && cross(hull[hull.length - 2], hull[hull.length - 1], p) <= 0) hull.pop();
      hull.push(p);
    }
    hull.pop();
  }
  return hull;
}
