import { CALM_LEVELS, CELLS, wallpaperPalette, wallpaperTiles, type WallpaperTexture, type WallpaperTheme } from "./palette";
import type { Mood, Scene, SceneFactory } from "./scene";
import { hash, MASCOT, Surface, TONES } from "./surface";

/** How long one picture takes to turn into the next, in seconds. */
export const DISSOLVE = 0.9;

/**
 * Keeps one canvas showing one scene. At every step the scene is drawn again on its grid of cells, the pixels of the
 * cells that changed are updated in memory, and the picture goes to the canvas in a single call: in WebKitGTK that
 * costs a tenth of drawing the same few hundred cells one by one.
 */
export class WallpaperPlayer {
  private readonly context: Pick<CanvasRenderingContext2D, "createImageData" | "putImageData">;
  private factory: SceneFactory | null = null;
  private scene: Scene | null = null;
  private live: Surface | null = null;
  private theme: WallpaperTheme | null = null;
  private texture: WallpaperTexture = "dots";
  /** The pixels of every cell value at every calm level, and those of the whole picture. */
  private tiles = new Uint32Array(0);
  private image: ImageData | null = null;
  private pixels = new Uint32Array(0);
  private size = 0;
  private cols = 0;
  private rows = 0;
  private calm = new Uint8Array(0);
  private side = 0;
  /** The tile each cell shows right now. */
  private shown = new Uint8Array(0);
  /** When a cell takes part in a dissolve, 0..1: from the ground up, unevenly. */
  private order = new Float32Array(0);
  private dissolveFrom = -Infinity;
  private repaint = true;

  constructor(context: Pick<CanvasRenderingContext2D, "createImageData" | "putImageData">) { this.context = context; }

  /**
   * The grid and the size of a cell in canvas pixels. The canvas itself was just resized, so it is empty: what it
   * showed is painted again from the bottom left, and the picture for the new size dissolves in over it.
   */
  resize(cols: number, rows: number, size: number, now: number, dissolve = true) {
    const shown = new Uint8Array(cols * rows), kept = size === this.size && this.shown.some(Boolean);
    if (kept) for (let y = 1; y <= Math.min(rows, this.rows); y += 1) {
      const from = (this.rows - y) * this.cols;
      shown.set(this.shown.subarray(from, from + Math.min(cols, this.cols)), (rows - y) * cols);
    }
    if (size !== this.size) { this.size = size; this.tiles = new Uint32Array(0); }
    this.cols = cols; this.rows = rows; this.shown = shown;
    this.calm = new Uint8Array(cols * rows);
    if (kept && dissolve) this.dissolve(now);
    this.order = new Float32Array(cols * rows);
    for (let y = 0, index = 0; y < rows; y += 1) for (let x = 0; x < cols; x += 1, index += 1) this.order[index] = (1 - y / rows) * 0.4 + hash(x, y, 77) * 0.58;
    this.image = this.context.createImageData(cols * size, rows * size);
    this.pixels = new Uint32Array(this.image.data.buffer);
    this.scene = null;
    this.repaint = true;
  }

  /** `now` in seconds: a new picture dissolves in from then on; new colors apply at once. */
  show(factory: SceneFactory | null, theme: WallpaperTheme, texture: WallpaperTexture, now: number, dissolve = true) {
    if (factory !== this.factory || theme.dark !== this.theme?.dark || theme.mascot !== this.theme?.mascot) {
      this.factory = factory; this.scene = null;
      this.dissolve(dissolve ? now : -Infinity);
    }
    this.theme = theme; this.texture = texture;
    this.tiles = new Uint32Array(0);
    this.repaint = true;
  }

  /** The picture steps back where there is text; the change dissolves in too. */
  setCalm(map: Uint8Array, now: number, dissolve = true) {
    if (map.length !== this.calm.length) return;
    this.calm = map;
    if (dissolve && !this.dissolving(now)) this.dissolve(now);
  }

  /** How many columns on the left are under a panel now. */
  setSide(side: number, now: number, dissolve = true) {
    if (side === this.side) return;
    this.side = side; this.scene = null;
    if (dissolve) this.dissolve(now);
  }

  /** Whatever changes from here on fades in, instead of switching at once. */
  dissolve(now: number) { this.dissolveFrom = now; }
  dissolving(now: number) { return now - this.dissolveFrom < DISSOLVE; }

  /** Draws the scene at `time` seconds; returns how many cells changed. */
  draw(time: number, mood: Mood, now: number): number {
    if (!this.theme || !this.image) return 0;
    if (!this.scene || !this.live) {
      this.scene = this.factory?.({ cols: this.cols, rows: this.rows, dark: this.theme.dark, mascot: this.theme.mascot, side: this.side }) ?? null;
      const still = new Surface(this.cols, this.rows);
      this.scene?.still(still);
      this.live = new Surface(this.cols, this.rows, still);
    }
    if (!this.tiles.length) this.tiles = new Uint32Array(wallpaperTiles(wallpaperPalette(this.theme), this.size, this.texture).buffer);
    this.live.reset();
    this.scene?.live(this.live, time, mood);

    const { cols, rows, size, shown, calm, order, repaint } = this, cells = this.live.cells, progress = (now - this.dissolveFrom) / DISSOLVE;
    // The mascot steps back as a whole: half a character would look broken.
    const character = MASCOT * TONES + 1, deepest = CALM_LEVELS - 1;
    let own = 0, covered = 0;
    for (let index = 0; index < cells.length; index += 1) if (cells[index] >= character) { own += 1; if (calm[index] === deepest) covered += 1; }
    const mascotCalm = covered > own * 0.12 ? deepest : 0;

    let changed = 0, left = cols, right = -1, top = rows, bottom = -1;
    for (let y = 0, index = 0; y < rows; y += 1) for (let x = 0; x < cols; x += 1, index += 1) {
      const cell = cells[index], tile = cell ? (cell >= character ? mascotCalm : calm[index]) * CELLS + cell : 0;
      const changes = tile !== shown[index] && (progress >= 1 || order[index] <= progress);
      if (changes) { shown[index] = tile; changed += 1; } else if (!repaint) continue;
      this.paint(x, y, shown[index]);
      if (x < left) left = x;
      if (x > right) right = x;
      if (y < top) top = y;
      bottom = y;
    }
    this.repaint = false;
    if (bottom >= 0) this.context.putImageData(this.image, 0, 0, left * size, top * size, (right - left + 1) * size, (bottom - top + 1) * size);
    return changed;
  }

  private paint(x: number, y: number, tile: number) {
    const { size, tiles, pixels } = this, width = this.cols * size;
    let from = tile * size * size, to = y * size * width + x * size;
    for (let row = 0; row < size; row += 1, to += width - size) for (let column = 0; column < size; column += 1) pixels[to++] = tiles[from++];
  }
}
