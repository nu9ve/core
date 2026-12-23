import { parseColor } from './color.ts';
import { cos, DrawListPath, sin, type Matrix } from './path.ts';

/** The codes of nu9ve-draw-list-v1 §2. */
export const OP = {
  END: 0,
  SAVE: 1,
  RESTORE: 2,
  CLIP: 3,
  TRANSFORM: 4,
  PATH: 5,
  LINEAR: 6,
  RADIAL: 7,
  FILL: 8,
  FILL_GRADIENT: 9,
  STROKE: 10,
  STROKE_GRADIENT: 11,
  LINE: 12,
  DASH: 13,
  ALPHA: 14,
} as const;

/** Clips a list may have at once. */
export const MAX_CLIPS = 7;

export type FillRule = 'nonzero' | 'evenodd';
export type DrawListStyle = string | DrawListGradient;

const CAPS: Record<string, number> = { butt: 0, round: 1, square: 2 };
const JOINS: Record<string, number> = { miter: 0, round: 1, bevel: 2 };
const IDENTITY: Matrix = [1, 0, 0, 1, 0, 0];
const NO_DASH: readonly number[] = [];

/** Every `begin()` of every recorder is another frame: a path or gradient knows if its number is of this one. */
let frames = 0;

/** What `createLinearGradient` and `createRadialGradient` give. */
export class DrawListGradient {
  /** Position, color and alpha of each stop, in order. */
  readonly stops: number[] = [];
  number = -1;
  frame = -1;

  constructor(
    readonly code: number,
    readonly points: readonly number[],
  ) {
    if (!points.every(Number.isFinite)) throw new TypeError('draw list: a gradient needs finite numbers');
    if (code === OP.RADIAL && (points[2] < 0 || points[5] < 0)) throw new RangeError('draw list: a radius is zero or more');
  }

  addColorStop(offset: number, color: string): void {
    if (!(offset >= 0 && offset <= 1)) throw new RangeError('draw list: a stop goes from 0 to 1');
    const { rgb, alpha } = parseColor(color);
    let at = this.stops.length;
    while (at > 0 && this.stops[at - 3] > offset) at -= 3;
    this.stops.splice(at, 0, offset, rgb, alpha);
    this.frame = -1;
  }

  /** Two equal points, or two equal circles, paint nothing. */
  get empty(): boolean {
    const p = this.points.map(Math.fround);
    if (!this.stops.length) return true;
    return this.code === OP.LINEAR ? p[0] === p[2] && p[1] === p[3] : p[0] === p[3] && p[1] === p[4] && p[2] === p[5];
  }
}

interface State {
  matrix: Matrix;
  /** Changes with every matrix: comparing numbers is cheaper than comparing six. */
  version: number;
  fill: DrawListStyle;
  stroke: DrawListStyle;
  width: number;
  cap: string;
  join: string;
  miter: number;
  dash: readonly number[];
  dashOffset: number;
  alpha: number;
  /** Clips made at this level of `save()`; with one or more, the level wrote a SAVE. */
  clips: number;
}

/** What the player has set after the orders written so far. */
interface Written {
  matrix: Matrix;
  width: number;
  cap: string;
  join: string;
  miter: number;
  dash: readonly number[];
  dashOffset: number;
  alpha: number;
}

const initialState = (): State => ({
  matrix: IDENTITY,
  version: 0,
  fill: '#000000',
  stroke: '#000000',
  width: 1,
  cap: 'butt',
  join: 'miter',
  miter: 10,
  dash: NO_DASH,
  dashOffset: 0,
  alpha: 1,
  clips: 0,
});
const initialWritten = (): Written => ({ matrix: IDENTITY, width: 1, cap: 'butt', join: 'miter', miter: 10, dash: NO_DASH, dashOffset: 0, alpha: 1 });

/**
 * A `CanvasRenderingContext2D` that paints nothing: between `begin()` and `end()` it writes the orders of a
 * nu9ve-draw-list-v1. What the list cannot say (text, images, shadows, blending) throws, never goes missing.
 */
export class DrawListRecorder {
  private buffer = new Float32Array(1 << 14);
  private size = 0;
  private paths = 0;
  private gradients = 0;
  private frame = -1;
  private state = initialState();
  private stack: State[] = [];
  private written = initialWritten();
  private writtenStack: Written[] = [];
  private clips = 0;
  private versions = 0;
  private path = new DrawListPath();
  /** The matrix the points of `path` are in. */
  private pathMatrix: Matrix = IDENTITY;
  private pathVersion = 0;

  /** Starts a list, with a new state and an empty canvas. */
  begin(): void {
    this.size = this.paths = this.gradients = this.clips = this.versions = 0;
    this.frame = ++frames;
    this.state = initialState();
    this.written = initialWritten();
    this.stack.length = this.writtenStack.length = 0;
    this.beginPath();
  }

  /** Ends the list and gives it. It is a view of the recorder's memory: it lasts until the next `begin()`. */
  end(): Float32Array {
    if (this.frame < 0) throw new Error('draw list: end() without begin()');
    while (this.stack.length) this.restore();
    if (this.state.clips) this.write(OP.RESTORE);
    this.write(OP.END);
    this.frame = -1;
    return this.buffer.subarray(0, this.size);
  }

  // --- State ---

  save(): void {
    this.stack.push(this.state);
    this.state = { ...this.state, clips: 0 };
  }

  restore(): void {
    const previous = this.stack.pop();
    if (!previous) return;
    if (this.state.clips) {
      this.write(OP.RESTORE);
      this.written = this.writtenStack.pop()!;
      this.clips -= this.state.clips;
    }
    this.state = previous;
  }

  get fillStyle(): DrawListStyle {
    return this.state.fill;
  }
  set fillStyle(value: DrawListStyle) {
    this.state.fill = value;
  }
  get strokeStyle(): DrawListStyle {
    return this.state.stroke;
  }
  set strokeStyle(value: DrawListStyle) {
    this.state.stroke = value;
  }
  // As in a canvas, a value that makes no sense is ignored.
  get lineWidth(): number {
    return this.state.width;
  }
  set lineWidth(value: number) {
    if (value > 0 && Number.isFinite(value)) this.state.width = value;
  }
  get lineCap(): string {
    return this.state.cap;
  }
  set lineCap(value: string) {
    if (value in CAPS) this.state.cap = value;
  }
  get lineJoin(): string {
    return this.state.join;
  }
  set lineJoin(value: string) {
    if (value in JOINS) this.state.join = value;
  }
  get miterLimit(): number {
    return this.state.miter;
  }
  set miterLimit(value: number) {
    if (value > 0 && Number.isFinite(value)) this.state.miter = value;
  }
  get lineDashOffset(): number {
    return this.state.dashOffset;
  }
  set lineDashOffset(value: number) {
    if (Number.isFinite(value)) this.state.dashOffset = value;
  }
  get globalAlpha(): number {
    return this.state.alpha;
  }
  set globalAlpha(value: number) {
    if (value >= 0 && value <= 1) this.state.alpha = value;
  }

  setLineDash(lengths: readonly number[]): void {
    if (!lengths.every((v) => v >= 0 && Number.isFinite(v))) return;
    this.state.dash = lengths.length % 2 ? [...lengths, ...lengths] : [...lengths];
  }
  getLineDash(): number[] {
    return [...this.state.dash];
  }

  // --- What the list cannot say. The value that asks for nothing is accepted. ---

  get globalCompositeOperation(): string {
    return 'source-over';
  }
  set globalCompositeOperation(value: string) {
    if (value !== 'source-over') unsupported(`globalCompositeOperation = ${value}`);
  }
  get shadowBlur(): number {
    return 0;
  }
  set shadowBlur(value: number) {
    if (value > 0) unsupported('shadowBlur');
  }
  get shadowOffsetX(): number {
    return 0;
  }
  set shadowOffsetX(value: number) {
    if (value) unsupported('shadowOffsetX');
  }
  get shadowOffsetY(): number {
    return 0;
  }
  set shadowOffsetY(value: number) {
    if (value) unsupported('shadowOffsetY');
  }
  get filter(): string {
    return 'none';
  }
  set filter(value: string) {
    if (value !== 'none') unsupported('filter');
  }
  /** Without blur or offset, a color casts no shadow. */
  shadowColor = 'rgba(0, 0, 0, 0)';
  fillText(): never {
    return unsupported('fillText');
  }
  strokeText(): never {
    return unsupported('strokeText');
  }
  measureText(): never {
    return unsupported('measureText');
  }
  drawImage(): never {
    return unsupported('drawImage');
  }
  putImageData(): never {
    return unsupported('putImageData');
  }
  getImageData(): never {
    return unsupported('getImageData');
  }
  createPattern(): never {
    return unsupported('createPattern');
  }
  createConicGradient(): never {
    return unsupported('createConicGradient');
  }
  /** The canvas of a list starts clear, so this does nothing until something is painted; then it cannot be said. */
  clearRect(): void {
    if (this.size) unsupported('clearRect after painting');
  }

  // --- Transform ---

  translate(x: number, y: number): void {
    this.transform(1, 0, 0, 1, x, y);
  }
  scale(x: number, y: number): void {
    this.transform(x, 0, 0, y, 0, 0);
  }
  rotate(angle: number): void {
    const c = cos(angle);
    const s = sin(angle);
    this.transform(c, s, -s, c, 0, 0);
  }
  transform(a: number, b: number, c: number, d: number, e: number, f: number): void {
    const m = this.state.matrix;
    this.setTransform(m[0] * a + m[2] * b, m[1] * a + m[3] * b, m[0] * c + m[2] * d, m[1] * c + m[3] * d, m[0] * e + m[2] * f + m[4], m[1] * e + m[3] * f + m[5]);
  }
  setTransform(a: number, b: number, c: number, d: number, e: number, f: number): void {
    if (!Number.isFinite(a + b + c + d + e + f)) return;
    this.state.matrix = [a, b, c, d, e, f];
    this.state.version = ++this.versions;
  }
  resetTransform(): void {
    this.setTransform(1, 0, 0, 1, 0, 0);
  }
  getTransform(): { a: number; b: number; c: number; d: number; e: number; f: number } {
    const [a, b, c, d, e, f] = this.state.matrix;
    return { a, b, c, d, e, f };
  }

  // --- The current path. A canvas fixes each point with the matrix of its moment; here it follows the matrix. ---

  private current(): DrawListPath {
    const { matrix, version } = this.state;
    if (this.pathVersion !== version) {
      const [a, b, c, d, e, f] = matrix;
      const det = a * d - b * c;
      if (det === 0) return this.path; // nothing is painted with this matrix, and the points wait in the last one
      const p = this.pathMatrix;
      const x = p[4] - e;
      const y = p[5] - f;
      this.path.map([
        (d * p[0] - c * p[1]) / det,
        (a * p[1] - b * p[0]) / det,
        (d * p[2] - c * p[3]) / det,
        (a * p[3] - b * p[2]) / det,
        (d * x - c * y) / det,
        (a * y - b * x) / det,
      ]);
      this.pathVersion = version;
      this.pathMatrix = matrix;
    }
    return this.path;
  }
  beginPath(): void {
    this.path = new DrawListPath();
    this.pathVersion = this.state.version;
    this.pathMatrix = this.state.matrix;
  }
  moveTo(x: number, y: number): void {
    this.current().moveTo(x, y);
  }
  lineTo(x: number, y: number): void {
    this.current().lineTo(x, y);
  }
  quadraticCurveTo(cx: number, cy: number, x: number, y: number): void {
    this.current().quadraticCurveTo(cx, cy, x, y);
  }
  bezierCurveTo(ax: number, ay: number, bx: number, by: number, x: number, y: number): void {
    this.current().bezierCurveTo(ax, ay, bx, by, x, y);
  }
  arc(x: number, y: number, r: number, from: number, to: number, counterclockwise?: boolean): void {
    this.current().arc(x, y, r, from, to, counterclockwise);
  }
  ellipse(x: number, y: number, rx: number, ry: number, rotation: number, from: number, to: number, counterclockwise?: boolean): void {
    this.current().ellipse(x, y, rx, ry, rotation, from, to, counterclockwise);
  }
  arcTo(x1: number, y1: number, x2: number, y2: number, r: number): void {
    this.current().arcTo(x1, y1, x2, y2, r);
  }
  rect(x: number, y: number, w: number, h: number): void {
    this.current().rect(x, y, w, h);
  }
  roundRect(x: number, y: number, w: number, h: number, radii?: number | readonly number[]): void {
    this.current().roundRect(x, y, w, h, radii);
  }
  closePath(): void {
    this.current().closePath();
  }

  // --- Painting ---

  createLinearGradient(x0: number, y0: number, x1: number, y1: number): DrawListGradient {
    return new DrawListGradient(OP.LINEAR, [x0, y0, x1, y1]);
  }
  createRadialGradient(x0: number, y0: number, r0: number, x1: number, y1: number, r1: number): DrawListGradient {
    return new DrawListGradient(OP.RADIAL, [x0, y0, r0, x1, y1, r1]);
  }

  fill(rule?: FillRule): void;
  fill(path: DrawListPath, rule?: FillRule): void;
  fill(first?: DrawListPath | FillRule, second?: FillRule): void {
    const given = first instanceof DrawListPath;
    this.paint(given ? first : this.current(), false, given ? second : first);
  }
  stroke(path?: DrawListPath): void {
    this.paint(path ?? this.current(), true);
  }
  fillRect(x: number, y: number, w: number, h: number): void {
    const path = new DrawListPath();
    path.rect(x, y, w, h);
    this.paint(path, false);
  }
  strokeRect(x: number, y: number, w: number, h: number): void {
    const path = new DrawListPath();
    path.rect(x, y, w, h);
    this.paint(path, true);
  }

  clip(rule?: FillRule): void;
  clip(path: DrawListPath, rule?: FillRule): void;
  clip(first?: DrawListPath | FillRule, second?: FillRule): void {
    const given = first instanceof DrawListPath;
    const path = given ? first : this.current();
    const rule = given ? second : first;
    if (++this.clips > MAX_CLIPS) throw new RangeError(`draw list: more than ${MAX_CLIPS} clips at once`);
    if (!this.state.clips++) {
      this.write(OP.SAVE);
      this.writtenStack.push({ ...this.written });
    }
    const number = this.setMatrix() ? this.numberPath(path) : this.numberPath(new DrawListPath());
    this.write(OP.CLIP, number, rule === 'evenodd' ? 1 : 0);
  }

  private paint(path: DrawListPath, stroke: boolean, rule?: FillRule): void {
    const { state, written } = this;
    const style = stroke ? state.stroke : state.fill;
    if (state.alpha === 0 || !path.segments().length) return;
    let color: { rgb: number; alpha: number } | undefined;
    if (typeof style === 'string') {
      color = parseColor(style);
      if (color.alpha === 0) return;
    } else if (!(style instanceof DrawListGradient)) unsupported('a style that is neither a color nor a gradient of this context');
    else if (style.empty) return;
    if (stroke && Math.fround(state.width) === 0) return;
    if (!this.setMatrix()) return;
    if (written.alpha !== state.alpha) {
      this.write(OP.ALPHA, state.alpha);
      written.alpha = state.alpha;
    }
    if (stroke) this.setLine();
    const number = color ? 0 : this.numberGradient(style as DrawListGradient);
    const shape = this.numberPath(path);
    if (stroke) {
      if (color) this.write(OP.STROKE, shape, color.rgb, color.alpha);
      else this.write(OP.STROKE_GRADIENT, shape, number);
    } else if (color) this.write(OP.FILL, shape, color.rgb, color.alpha, rule === 'evenodd' ? 1 : 0);
    else this.write(OP.FILL_GRADIENT, shape, number, rule === 'evenodd' ? 1 : 0);
  }

  /** False when the matrix flattens everything, so there is nothing to paint. */
  private setMatrix(): boolean {
    const m = this.state.matrix;
    const w = this.written.matrix;
    if (m === w) return true;
    if (Math.fround(m[0]) * Math.fround(m[3]) - Math.fround(m[1]) * Math.fround(m[2]) === 0) return false;
    if (m[0] !== w[0] || m[1] !== w[1] || m[2] !== w[2] || m[3] !== w[3] || m[4] !== w[4] || m[5] !== w[5]) {
      this.write(OP.TRANSFORM, m[0], m[1], m[2], m[3], m[4], m[5]);
    }
    this.written.matrix = m;
    return true;
  }

  private setLine(): void {
    const { state, written } = this;
    if (state.width !== written.width || state.cap !== written.cap || state.join !== written.join || state.miter !== written.miter) {
      this.write(OP.LINE, state.width, CAPS[state.cap], JOINS[state.join], state.miter);
      written.width = state.width;
      written.cap = state.cap;
      written.join = state.join;
      written.miter = state.miter;
    }
    // All zeros is a solid line, as in a canvas.
    const dash = state.dash.some((v) => Math.fround(v) > 0) ? state.dash : NO_DASH;
    const equal = dash.length === written.dash.length && dash.every((v, i) => v === written.dash[i]);
    if (equal && (!dash.length || state.dashOffset === written.dashOffset)) return;
    this.write(OP.DASH, dash.length ? state.dashOffset : 0, dash.length);
    this.append(dash);
    written.dash = dash;
    written.dashOffset = state.dashOffset;
  }

  private numberPath(path: DrawListPath): number {
    const data = path.segments();
    if (path.frame !== this.frame) {
      this.write(OP.PATH, data.length);
      this.append(data);
      path.frame = this.frame;
      path.number = this.paths++;
    }
    return path.number;
  }

  private numberGradient(gradient: DrawListGradient): number {
    if (gradient.frame !== this.frame) {
      this.write(gradient.code);
      this.append(gradient.points);
      this.write(gradient.stops.length / 3);
      this.append(gradient.stops);
      gradient.frame = this.frame;
      gradient.number = this.gradients++;
    }
    return gradient.number;
  }

  // --- The list ---

  private room(count: number): void {
    if (this.frame < 0) throw new Error('draw list: painting without begin()');
    if (this.size + count <= this.buffer.length) return;
    const larger = new Float32Array(Math.max(this.buffer.length * 2, this.size + count));
    larger.set(this.buffer.subarray(0, this.size));
    this.buffer = larger;
  }
  private write(...values: number[]): void {
    this.append(values);
  }
  private append(values: readonly number[]): void {
    this.room(values.length);
    const { buffer } = this;
    let at = this.size;
    for (let i = 0; i < values.length; i++) buffer[at++] = values[i];
    this.size = at;
  }
}

function unsupported(what: string): never {
  throw new Error(`draw list: ${what} is not part of nu9ve-draw-list-v1`);
}
