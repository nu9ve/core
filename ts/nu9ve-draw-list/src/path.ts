/** `[a, b, c, d, e, f]`: takes `(x, y)` to `(a·x + c·y + e, b·x + d·y + f)`. */
export type Matrix = readonly [number, number, number, number, number, number];

export const SEGMENT = { MOVE: 0, LINE: 1, QUAD: 2, CUBIC: 3, CLOSE: 4 } as const;

const TAU = Math.PI * 2;
const KAPPA = 0.5522847498;

// Engines disagree on the last digit of these; rounded, the same calls give the same bytes everywhere.
const round = (v: number) => (Math.abs(v) < 1e4 ? Math.round(v * 1e11) / 1e11 : v);
export const sin = (v: number) => round(Math.sin(v));
export const cos = (v: number) => round(Math.cos(v));
const tan = (v: number) => round(Math.tan(v));
const length = (x: number, y: number) => Math.sqrt(x * x + y * y);
const same = (a: number, b: number) => Math.fround(a) === Math.fround(b);

/** A path with the methods of `Path2D`, kept as the segments of the list: arcs arrive as cubics. */
export class DrawListPath {
  /** Codes and coordinates, as in the list. Read `segments()` to get them without a last move that draws nothing. */
  protected data: number[] = [];
  private startX = 0;
  private startY = 0;
  private x = 0;
  private y = 0;
  /** There is a current point. */
  private open = false;
  /** The current subpath has a segment, so closing it means something. */
  private drawn = false;
  /** The last thing written was a move. */
  private moved = false;
  /** Where the recorder wrote it: its number in the list of `frame`. */
  number = -1;
  frame = -1;

  constructor(path?: DrawListPath) {
    if (path === undefined) return;
    if (!(path instanceof DrawListPath)) throw new TypeError('draw list: a path is only made from another path');
    this.addPath(path);
  }

  segments(): readonly number[] {
    if (this.moved) {
      this.data.length -= 3;
      this.moved = false;
      this.drawn = false;
      this.pending = true;
    }
    return this.data;
  }
  /** The move of the current subpath was not written (or was taken back): it is written before the next segment. */
  private pending = false;

  moveTo(x: number, y: number): void {
    if (!Number.isFinite(x + y)) return;
    if (this.moved) this.data.length -= 3;
    this.frame = -1;
    this.data.push(SEGMENT.MOVE, x, y);
    this.x = this.startX = x;
    this.y = this.startY = y;
    this.open = this.moved = true;
    this.drawn = this.pending = false;
  }

  /** Before writing a segment: the path changes, and a move that was taken back returns. */
  private segment(): void {
    if (this.pending) this.moveTo(this.startX, this.startY);
    this.frame = -1;
    this.moved = false;
    this.drawn = true;
  }

  lineTo(x: number, y: number): void {
    if (!Number.isFinite(x + y)) return;
    if (!this.open) return this.moveTo(x, y);
    if (same(x, this.x) && same(y, this.y)) return;
    this.segment();
    this.data.push(SEGMENT.LINE, x, y);
    this.x = x;
    this.y = y;
  }

  quadraticCurveTo(cx: number, cy: number, x: number, y: number): void {
    if (!Number.isFinite(cx + cy + x + y)) return;
    if (!this.open) this.moveTo(cx, cy);
    if (same(cx, this.x) && same(cy, this.y) && same(x, this.x) && same(y, this.y)) return;
    this.segment();
    this.data.push(SEGMENT.QUAD, cx, cy, x, y);
    this.x = x;
    this.y = y;
  }

  bezierCurveTo(ax: number, ay: number, bx: number, by: number, x: number, y: number): void {
    if (!Number.isFinite(ax + ay + bx + by + x + y)) return;
    if (!this.open) this.moveTo(ax, ay);
    if (same(ax, this.x) && same(ay, this.y) && same(bx, this.x) && same(by, this.y) && same(x, this.x) && same(y, this.y)) return;
    this.segment();
    this.data.push(SEGMENT.CUBIC, ax, ay, bx, by, x, y);
    this.x = x;
    this.y = y;
  }

  closePath(): void {
    if (!this.drawn) return;
    this.frame = -1;
    this.data.push(SEGMENT.CLOSE);
    this.x = this.startX;
    this.y = this.startY;
    this.drawn = false;
  }

  rect(x: number, y: number, w: number, h: number): void {
    if (!Number.isFinite(x + y + w + h)) return;
    this.moveTo(x, y);
    this.lineTo(x + w, y);
    this.lineTo(x + w, y + h);
    this.lineTo(x, y + h);
    this.closePath();
  }

  roundRect(x: number, y: number, w: number, h: number, radii: number | readonly number[] = 0): void {
    if (!Number.isFinite(x + y + w + h)) return;
    const given = typeof radii === 'number' ? [radii] : radii;
    if (given.length < 1 || given.length > 4 || given.some((r) => !(r >= 0) || typeof r !== 'number')) {
      throw new RangeError('draw list: roundRect takes one to four radii, zero or more');
    }
    const [r0, r1 = r0, r2 = r0, r3 = r1] = given;
    let corners = [r0, r1, r2, r3]; // top left, top right, bottom right, bottom left
    if (w < 0) {
      x += w;
      w = -w;
      corners = [corners[1], corners[0], corners[3], corners[2]];
    }
    if (h < 0) {
      y += h;
      h = -h;
      corners = [corners[3], corners[2], corners[1], corners[0]];
    }
    const fit = (side: number, sum: number) => (sum > side ? side / sum : 1);
    const k = Math.min(
      fit(w, corners[0] + corners[1]),
      fit(w, corners[2] + corners[3]),
      fit(h, corners[0] + corners[3]),
      fit(h, corners[1] + corners[2]),
    );
    const [a, b, c, d] = corners.map((r) => r * k);
    const q = 1 - KAPPA;
    this.moveTo(x + a, y);
    this.lineTo(x + w - b, y);
    this.bezierCurveTo(x + w - b * q, y, x + w, y + b * q, x + w, y + b);
    this.lineTo(x + w, y + h - c);
    this.bezierCurveTo(x + w, y + h - c * q, x + w - c * q, y + h, x + w - c, y + h);
    this.lineTo(x + d, y + h);
    this.bezierCurveTo(x + d * q, y + h, x, y + h - d * q, x, y + h - d);
    this.lineTo(x, y + a);
    this.bezierCurveTo(x, y + a * q, x + a * q, y, x + a, y);
    this.closePath();
  }

  arc(x: number, y: number, r: number, from: number, to: number, counterclockwise = false): void {
    this.ellipse(x, y, r, r, 0, from, to, counterclockwise);
  }

  ellipse(x: number, y: number, rx: number, ry: number, rotation: number, from: number, to: number, counterclockwise = false): void {
    if (!Number.isFinite(x + y + rx + ry + rotation + from + to)) return;
    if (rx < 0 || ry < 0) throw new RangeError('draw list: a radius is zero or more');
    // As browsers do: going the other way round a whole number of turns is a full turn, not nothing.
    let sweep = to - from;
    if (counterclockwise) {
      if (sweep > 0) sweep = (sweep % TAU) - TAU;
      else if (sweep < -TAU) sweep = -TAU;
    } else if (sweep < 0) sweep = (sweep % TAU) + TAU;
    else if (sweep > TAU) sweep = TAU;
    const cr = cos(rotation);
    const sr = sin(rotation);
    const px = (c: number, s: number) => x + rx * c * cr - ry * s * sr;
    const py = (c: number, s: number) => y + rx * c * sr + ry * s * cr;
    let c0 = cos(from);
    let s0 = sin(from);
    this.lineTo(px(c0, s0), py(c0, s0)); // moves when there is no current point
    if (sweep === 0) return;
    const pieces = Math.max(1, Math.ceil(Math.abs(sweep) / (Math.PI / 2) - 1e-9));
    const step = sweep / pieces;
    const t = (4 / 3) * tan(step / 4);
    for (let i = 1; i <= pieces; i++) {
      const c1 = cos(from + step * i);
      const s1 = sin(from + step * i);
      this.bezierCurveTo(px(c0 - t * s0, s0 + t * c0), py(c0 - t * s0, s0 + t * c0), px(c1 + t * s1, s1 - t * c1), py(c1 + t * s1, s1 - t * c1), px(c1, s1), py(c1, s1));
      c0 = c1;
      s0 = s1;
    }
  }

  arcTo(x1: number, y1: number, x2: number, y2: number, r: number): void {
    if (!Number.isFinite(x1 + y1 + x2 + y2 + r)) return;
    if (r < 0) throw new RangeError('draw list: a radius is zero or more');
    if (!this.open) this.moveTo(x1, y1);
    let ax = this.x - x1;
    let ay = this.y - y1;
    let bx = x2 - x1;
    let by = y2 - y1;
    const la = length(ax, ay);
    const lb = length(bx, by);
    const cross = ax * by - ay * bx;
    if (!la || !lb || !r || Math.abs(cross) < 1e-9) return this.lineTo(x1, y1);
    ax /= la;
    ay /= la;
    bx /= lb;
    by /= lb;
    // Without trigonometry until the arc: the half angle comes from the cosine of the whole one.
    const cosine = Math.max(-1, Math.min(1, ax * bx + ay * by));
    const cosHalf = Math.sqrt((1 + cosine) / 2);
    const sinHalf = Math.sqrt((1 - cosine) / 2);
    const reach = (r * cosHalf) / sinHalf;
    const mid = length(ax + bx, ay + by);
    const cx = x1 + ((ax + bx) / mid) * (r / sinHalf);
    const cy = y1 + ((ay + by) / mid) * (r / sinHalf);
    const fromX = x1 + ax * reach;
    const fromY = y1 + ay * reach;
    this.lineTo(fromX, fromY);
    const from = round(Math.atan2(fromY - cy, fromX - cx));
    const to = round(Math.atan2(y1 + by * reach - cy, x1 + bx * reach - cx));
    this.arc(cx, cy, r, from, to, cross > 0);
  }

  addPath(path: DrawListPath, matrix?: { a: number; b: number; c: number; d: number; e: number; f: number }): void {
    const added = path.segments().slice();
    if (matrix) mapSegments(added, [matrix.a, matrix.b, matrix.c, matrix.d, matrix.e, matrix.f]);
    if (!added.length) return;
    this.segments(); // takes back a last move of this path: the added one brings its own
    this.frame = -1;
    for (const value of added) this.data.push(value);
    this.open = true;
    this.moved = this.pending = false;
    // The current point is the end of what was added.
    let i = 0;
    while (i < added.length) {
      const code = added[i];
      if (code === SEGMENT.CLOSE) {
        this.x = this.startX;
        this.y = this.startY;
        this.drawn = false;
        i += 1;
        continue;
      }
      i += SEGMENT_SIZE[code];
      this.x = added[i - 2];
      this.y = added[i - 1];
      if (code === SEGMENT.MOVE) {
        this.startX = this.x;
        this.startY = this.y;
        this.drawn = false;
      } else this.drawn = true;
    }
  }

  /** Moves every point, the current one included. */
  map(m: Matrix): void {
    this.frame = -1;
    mapSegments(this.data, m);
    const { x, y, startX, startY } = this;
    this.x = m[0] * x + m[2] * y + m[4];
    this.y = m[1] * x + m[3] * y + m[5];
    this.startX = m[0] * startX + m[2] * startY + m[4];
    this.startY = m[1] * startX + m[3] * startY + m[5];
  }
}

/** Values of each segment, its code included. */
const SEGMENT_SIZE = [3, 3, 5, 7, 1];

function mapSegments(data: number[], m: Matrix): void {
  let i = 0;
  while (i < data.length) {
    const end = i + SEGMENT_SIZE[data[i]];
    for (i += 1; i < end; i += 2) {
      const x = data[i];
      const y = data[i + 1];
      data[i] = m[0] * x + m[2] * y + m[4];
      data[i + 1] = m[1] * x + m[3] * y + m[5];
    }
    i = end;
  }
}
