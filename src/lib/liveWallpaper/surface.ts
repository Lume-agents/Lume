/**
 * Live wallpapers are drawn on a coarse grid of cells, each holding a pigment and a tone. Nothing here
 * touches the DOM: a scene is a pure function of size, theme and time, so the Workspace, the settings
 * previews and the tests all run the same code.
 */
export const TONES = 8;

/** Ink, accent and glow follow the theme; the mascot keeps its own colors in either mode. */
export const INK = 0;
export const ACCENT = 1;
export const GLOW = 2;
export const MASCOT = 3;
export const PIGMENTS = 4;

/** A cell value: 0 is empty, the rest pack pigment and tone (1 faint … 8 strong). */
export const cellOf = (pigment: number, tone: number) => (tone < 1 ? 0 : pigment * TONES + (tone > TONES ? TONES : tone | 0));
export const toneOf = (cell: number) => (cell ? ((cell - 1) % TONES) + 1 : 0);
export const pigmentOf = (cell: number) => (cell ? ((cell - 1) / TONES) | 0 : 0);
/** Returned by a fill to leave the cell as it is. */
export const SKIP = -1;

export type Fill = number | ((x: number, y: number) => number);

/** A repeatable random number in 0..1 for a cell, a drop, a star… */
export function hash(x: number, y = 0, seed = 0): number {
  let h = Math.imul(x | 0, 374761393) ^ Math.imul(y | 0, 668265263) ^ Math.imul((seed | 0) + 1, 1442695040);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  h = Math.imul(h ^ (h >>> 16), 2246822519);
  return ((h ^ (h >>> 15)) >>> 0) / 4294967296;
}

const smooth = (t: number) => t * t * (3 - 2 * t);
export const clamp = (value: number, low = 0, high = 1) => (value < low ? low : value > high ? high : value);
export const mix = (a: number, b: number, t: number) => a + (b - a) * t;
/** 0 before `from`, 1 after `to`, eased in between. */
export const ramp = (from: number, to: number, value: number) => smooth(clamp((value - from) / (to - from)));

export function noise1(x: number, seed = 0): number {
  const i = Math.floor(x);
  return mix(hash(i, 0, seed), hash(i + 1, 0, seed), smooth(x - i));
}
export function noise2(x: number, y: number, seed = 0): number {
  const i = Math.floor(x), j = Math.floor(y), u = smooth(x - i), v = smooth(y - j);
  return mix(mix(hash(i, j, seed), hash(i + 1, j, seed), u), mix(hash(i, j + 1, seed), hash(i + 1, j + 1, seed), u), v);
}
/** Gradient noise in about -1..1: rounder shapes than `noise2`, for lines that follow it. */
export function swell(x: number, y: number, seed = 0): number {
  const i = Math.floor(x), j = Math.floor(y), u = x - i, v = y - j;
  const corner = (dx: number, dy: number) => { const angle = hash(i + dx, j + dy, seed) * Math.PI * 2; return Math.cos(angle) * (u - dx) + Math.sin(angle) * (v - dy); };
  const ease = (t: number) => t * t * t * (t * (t * 6 - 15) + 10);
  return mix(mix(corner(0, 0), corner(1, 0), ease(u)), mix(corner(0, 1), corner(1, 1), ease(u)), ease(v)) * 1.5;
}
/** Layered noise, still in 0..1. */
export function fbm(x: number, y: number, seed = 0, octaves = 3): number {
  let sum = 0, weight = 0.5, total = 0;
  for (let octave = 0; octave < octaves; octave += 1) {
    sum += noise2(x, y, seed + octave * 17) * weight;
    total += weight; weight *= 0.5; x = x * 2.03 + 11.3; y = y * 2.03 + 7.7;
  }
  return sum / total;
}

const BAYER = [
  0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22,
  3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21,
];
/** The ordered-dither threshold of a cell, 0..1. */
export const threshold = (x: number, y: number) => (BAYER[(y & 7) * 8 + (x & 7)] + 0.5) / 64;
/** Rounds a fractional tone to a whole one, breaking gradients into a pixel pattern. */
export function dither(x: number, y: number, level: number): number {
  const base = Math.floor(level);
  return level - base > threshold(x, y) ? base + 1 : base;
}

export interface Sprite { width: number; height: number; cells: Int16Array }
/**
 * Pixel art as text: `.` leaves the cell alone, `_` carves it empty, `1`–`8` are ink tones, `a`–`h` accent
 * tones and `A`–`H` glow tones. Letters found in `mascot` are that character's own colors, in order.
 */
export function sprite(art: string, mascot = ""): Sprite {
  const rows = art.split("\n").map((row) => row.trim()).filter(Boolean);
  const width = Math.max(...rows.map((row) => row.length));
  const cells = new Int16Array(width * rows.length).fill(SKIP);
  const read = (letter: string) => {
    const own = mascot.indexOf(letter);
    if (own >= 0) return cellOf(MASCOT, own + 1);
    if (letter === "_") return 0;
    if (letter >= "1" && letter <= "8") return cellOf(INK, Number(letter));
    if (letter >= "a" && letter <= "h") return cellOf(ACCENT, letter.charCodeAt(0) - 96);
    if (letter >= "A" && letter <= "H") return cellOf(GLOW, letter.charCodeAt(0) - 64);
    return SKIP;
  };
  rows.forEach((row, y) => { for (let x = 0; x < row.length; x += 1) cells[y * width + x] = read(row[x]); });
  return { width, height: rows.length, cells };
}

export class Surface {
  readonly cols: number;
  readonly rows: number;
  readonly cells: Uint8Array;
  readonly depth: Uint8Array;
  /** Paint goes behind whatever was drawn at a higher depth. */
  z = 0;
  private readonly base?: Surface;
  private left = 0;
  private top = 0;
  private right: number;
  private bottom: number;

  /** With a `base` this is the moving layer over it: it starts as a copy and respects the depths painted there. */
  constructor(cols: number, rows: number, base?: Surface) {
    this.cols = cols;
    this.rows = rows;
    this.base = base;
    this.cells = new Uint8Array(cols * rows);
    this.depth = base ? base.depth : new Uint8Array(cols * rows);
    this.right = cols;
    this.bottom = rows;
  }

  /** Keeps what `draw` paints inside a rectangle, like rain behind a window. */
  within(x: number, y: number, width: number, height: number, draw: () => void) {
    this.left = clamp(Math.round(x), 0, this.cols); this.right = clamp(Math.round(x + width), 0, this.cols);
    this.top = clamp(Math.round(y), 0, this.rows); this.bottom = clamp(Math.round(y + height), 0, this.rows);
    draw();
    this.left = this.top = 0; this.right = this.cols; this.bottom = this.rows;
  }

  reset() {
    if (this.base) this.cells.set(this.base.cells);
    else { this.cells.fill(0); this.depth.fill(0); }
    this.z = 0;
  }

  get(x: number, y: number): number {
    return x < 0 || y < 0 || x >= this.cols || y >= this.rows ? 0 : this.cells[y * this.cols + x];
  }

  set(x: number, y: number, cell: number) {
    x = Math.round(x); y = Math.round(y);
    if (cell < 0 || x < this.left || y < this.top || x >= this.right || y >= this.bottom) return;
    const index = y * this.cols + x;
    if (this.z < this.depth[index]) return;
    this.cells[index] = cell;
    if (!this.base) this.depth[index] = this.z;
  }

  /** Like `set`, but only where nothing brighter is drawn: light, mist and glitter. */
  light(x: number, y: number, cell: number) {
    x = Math.round(x); y = Math.round(y);
    if (cell <= 0 || x < this.left || y < this.top || x >= this.right || y >= this.bottom) return;
    const index = y * this.cols + x;
    if (this.z < this.depth[index] || toneOf(this.cells[index]) >= toneOf(cell)) return;
    this.cells[index] = cell;
  }

  /** Colors what is already drawn, as light falling on it does; empty cells take the light only where `air` allows. */
  tint(x: number, y: number, pigment: number, strength: number, air = 0) {
    x = Math.round(x); y = Math.round(y);
    if (strength <= 0 || x < this.left || y < this.top || x >= this.right || y >= this.bottom) return;
    const index = y * this.cols + x, current = this.cells[index];
    if (this.z < this.depth[index] || pigmentOf(current) === MASCOT) return;
    const tone = toneOf(current);
    if (!tone) { this.cells[index] = cellOf(pigment, dither(x, y, strength * air * TONES)); return; }
    if (strength > threshold(x, y) * 0.9) this.cells[index] = cellOf(pigment, Math.min(TONES, tone + Math.round(strength * 2)));
  }

  rect(x: number, y: number, width: number, height: number, fill: Fill) {
    const x0 = Math.round(x), y0 = Math.round(y), x1 = Math.round(x + width), y1 = Math.round(y + height);
    for (let cy = Math.max(0, y0); cy < Math.min(this.rows, y1); cy += 1) {
      for (let cx = Math.max(0, x0); cx < Math.min(this.cols, x1); cx += 1) this.set(cx, cy, typeof fill === "number" ? fill : fill(cx, cy));
    }
  }

  /** The outline of a rectangle, `weight` cells thick, inside its bounds. */
  frame(x: number, y: number, width: number, height: number, fill: Fill, weight = 1) {
    this.rect(x, y, width, weight, fill);
    this.rect(x, y + height - weight, width, weight, fill);
    this.rect(x, y + weight, weight, height - weight * 2, fill);
    this.rect(x + width - weight, y + weight, weight, height - weight * 2, fill);
  }

  line(x0: number, y0: number, x1: number, y1: number, fill: Fill, weight = 1) {
    const steps = Math.max(1, Math.ceil(Math.max(Math.abs(x1 - x0), Math.abs(y1 - y0))));
    for (let step = 0; step <= steps; step += 1) {
      const x = Math.round(mix(x0, x1, step / steps)), y = Math.round(mix(y0, y1, step / steps));
      if (weight === 1) this.set(x, y, typeof fill === "number" ? fill : fill(x, y));
      else this.rect(x - (weight >> 1), y - (weight >> 1), weight, weight, fill);
    }
  }

  ellipse(cx: number, cy: number, rx: number, ry: number, fill: Fill) {
    for (let y = Math.max(0, Math.floor(cy - ry)); y <= Math.min(this.rows - 1, Math.ceil(cy + ry)); y += 1) {
      const reach = 1 - ((y - cy) / ry) ** 2;
      if (reach <= 0) continue;
      const half = rx * Math.sqrt(reach);
      for (let x = Math.max(0, Math.ceil(cx - half)); x <= Math.min(this.cols - 1, Math.floor(cx + half)); x += 1) this.set(x, y, typeof fill === "number" ? fill : fill(x, y));
    }
  }
  disc(cx: number, cy: number, radius: number, fill: Fill) { this.ellipse(cx, cy, radius, radius, fill); }

  /** Fills a closed outline given as [x, y] corners. */
  shape(points: ReadonlyArray<readonly [number, number]>, fill: Fill) {
    let top = Infinity, bottom = -Infinity;
    for (const [, y] of points) { top = Math.min(top, y); bottom = Math.max(bottom, y); }
    for (let y = Math.max(0, Math.round(top)); y <= Math.min(this.rows - 1, Math.round(bottom)); y += 1) {
      const crossings: number[] = [], scan = y + 0.01;
      for (let index = 0; index < points.length; index += 1) {
        const [ax, ay] = points[index], [bx, by] = points[(index + 1) % points.length];
        if (ay <= scan !== by <= scan) crossings.push(ax + ((scan - ay) / (by - ay)) * (bx - ax));
      }
      crossings.sort((a, b) => a - b);
      for (let pair = 0; pair + 1 < crossings.length; pair += 2) {
        for (let x = Math.max(0, Math.round(crossings[pair])); x <= Math.min(this.cols - 1, Math.round(crossings[pair + 1])); x += 1) this.set(x, y, typeof fill === "number" ? fill : fill(x, y));
      }
    }
  }

  sprite(art: Sprite, x: number, y: number, flip = false) {
    const left = Math.round(x), top = Math.round(y);
    for (let row = 0; row < art.height; row += 1) {
      for (let column = 0; column < art.width; column += 1) {
        const cell = art.cells[row * art.width + column];
        if (cell !== SKIP) this.set(left + (flip ? art.width - 1 - column : column), top + row, cell);
      }
    }
  }
}
