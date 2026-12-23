import type { LiveWallpaper } from "$lib/domain";
import type { MascotVariant } from "$lib/effortMood";
import { calmMap, type CalmArea } from "./calm";
import { blend, inkOn, type Rgb, type WallpaperTheme } from "./palette";
import { WallpaperPlayer } from "./player";
import type { Mood, SceneFactory } from "./scene";
import { wallpaperScenes } from "./catalog";
import { clamp } from "./surface";

export interface StageOptions {
  settings: LiveWallpaper;
  mascot: MascotVariant;
  /** The colors behind the picture, as hex. */
  backdrop: string[];
  /** Anything that changes when the colors around the canvas do, so they are read again. */
  look?: string;
  /** How many agents are at work, and whether one of them waits for an answer. */
  agents?: number;
  asking?: boolean;
  /** Set while nobody can see the picture. */
  paused?: boolean;
  /** A fixed grid with cells of `size` canvas pixels, scaled by CSS: the small previews. */
  grid?: { cols: number; rows: number; size: number };
  /** Elements with text over the picture; it steps back around what is inside them. */
  reading?: () => Iterable<Element>;
  /** A panel over the left side of the picture. */
  beside?: () => Element | null;
}

// Six steps a second are plenty for a picture that barely moves, and three while another window has the attention.
const FOCUSED_MS = 165, UNFOCUSED_MS = 330, STILL_MS = 1000, SMOOTH_MS = 50, READING_MS = 450;
/** A pane that is still being dragged or sliding open keeps its picture until it settles. */
const SETTLE_MS = 140;

let probe: CanvasRenderingContext2D | null = null;
/** Any CSS color as plain channels; a translucent one is mixed with what is `under` it. */
function resolveColor(color: string, under: Rgb): Rgb {
  if (!probe) {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 1;
    probe = canvas.getContext("2d", { willReadFrequently: true });
  }
  if (!probe) return under;
  probe.clearRect(0, 0, 1, 1);
  probe.fillStyle = color;
  probe.fillRect(0, 0, 1, 1);
  const [red, green, blue, alpha] = probe.getImageData(0, 0, 1, 1).data;
  return blend(under, [red, green, blue], alpha / 255);
}
const fromHex = (color: string) => [1, 3, 5].map((index) => Number.parseInt(color.slice(index, index + 2), 16)) as Rgb;

/** A cell of about 6.5 CSS pixels on a common screen; it follows the window, not the pane, so splitting never resizes the dots. */
function cellSize(ratio: number): number {
  const ideal = Math.min(window.innerWidth / 290, window.innerHeight / 150);
  return Math.max(2, Math.round(clamp(ideal, 4, 12) * ratio));
}

/**
 * Plays a live wallpaper on a canvas. The canvas takes its colors from CSS: `color` for the ink and `outline-color`
 * for the accent. It only works while the picture moves and someone can see it.
 */
export function mountWallpaper(canvas: HTMLCanvasElement, first: StageOptions): { update(next: StageOptions): void; destroy(): void } {
  const context = canvas.getContext("2d");
  if (!context) return { update: () => undefined, destroy: () => undefined };
  const player = new WallpaperPlayer(context), host = canvas.parentElement ?? canvas;
  const calmer = window.matchMedia("(prefers-reduced-motion: reduce)");
  const mood: Mood = { busy: 0, asking: 0, agents: 0, minutes: 0 };
  let options = first, factory: SceneFactory | null = null, wanted = "", drawn = false;
  let cols = 0, rows = 0, size = 0, areas = "", side = 0, areasAt = -Infinity, resizedAt = -Infinity;
  let timer = 0, frame = 0, last = 0, alive = true;
  /** Set when the box or the window may have another size; asking for it at every step would cost a layout each time. */
  let unmeasured = true;

  const seconds = () => performance.now() / 1000;
  const scene = () => wallpaperScenes.find(({ id }) => id === options.settings.scene);
  const moving = () => options.settings.motion && !calmer.matches;
  const goal = () => ({ busy: options.settings.reactive && options.agents ? 1 : 0, asking: options.settings.reactive && options.asking ? 1 : 0 });

  function fit() {
    if (!unmeasured || (cols && (seconds() - resizedAt) * 1000 < SETTLE_MS)) return;
    unmeasured = false;
    let next = options.grid;
    if (!next) {
      const ratio = window.devicePixelRatio || 1, cell = cellSize(ratio);
      next = { cols: Math.ceil((host.clientWidth * ratio) / cell), rows: Math.ceil((host.clientHeight * ratio) / cell), size: cell };
      canvas.style.width = `${(next.cols * cell) / ratio}px`; canvas.style.height = `${(next.rows * cell) / ratio}px`;
    }
    if (!next.cols || !next.rows || (next.cols === cols && next.rows === rows && next.size === size)) return;
    ({ cols, rows, size } = next);
    canvas.width = cols * size; canvas.height = rows * size;
    player.resize(cols, rows, size, seconds(), !calmer.matches);
    areas = ""; areasAt = -Infinity;
  }

  /** How far the panel on the left reaches, in cells. */
  function covered(): number {
    const origin = canvas.getBoundingClientRect(), panel = options.beside?.()?.getBoundingClientRect();
    return panel && origin.width ? clamp(Math.ceil(((panel.right - origin.left) / origin.width) * cols), 0, cols >> 1) : 0;
  }

  /** Where there is text now, in cells. Rows of text start and end at the first and last child of each element. */
  function readingAreas(): CalmArea[] {
    const origin = canvas.getBoundingClientRect(), unit = origin.width / cols, found: CalmArea[] = [];
    if (!unit) return found;
    for (const element of options.reading?.() ?? []) {
      const start = element.firstElementChild?.getBoundingClientRect(), end = element.lastElementChild?.getBoundingClientRect();
      if (!start || !end) continue;
      const clip = (element.parentElement ?? element).getBoundingClientRect();
      const top = Math.max(clip.top, Math.min(start.top, end.top)), bottom = Math.min(clip.bottom, Math.max(start.bottom, end.bottom));
      const left = Math.min(start.left, end.left), right = Math.max(start.right, end.right);
      if (bottom - top < 1 || right - left < 1) continue;
      found.push({ left: Math.floor((left - origin.left) / unit), top: Math.floor((top - origin.top) / unit), right: Math.ceil((right - origin.left) / unit), bottom: Math.ceil((bottom - origin.top) / unit) });
    }
    return found;
  }

  function applyTheme(dissolve: boolean) {
    const style = getComputedStyle(canvas), backdrop = options.backdrop.map(fromHex), under = backdrop[0];
    const theme: WallpaperTheme = {
      ...inkOn(backdrop, resolveColor(style.color, under)), accent: resolveColor(style.outlineColor, under),
      backdrop, mono: !options.settings.themed, mascot: options.mascot, strength: options.settings.strength / 100,
    };
    player.show(factory, theme, options.settings.texture, seconds(), dissolve);
  }

  function step() {
    frame = 0;
    if (!alive) return;
    const now = seconds(), passed = Math.min(1, now - last), target = goal();
    last = now;
    fit();
    if (options.reading && (now - areasAt) * 1000 >= READING_MS) {
      areasAt = now;
      // A panel still sliding open moves nobody: the place counts once it is the same twice.
      const before = side;
      side = covered();
      if (side === before || !areas) player.setSide(side, now, areas !== "");
      const next = readingAreas(), key = JSON.stringify(next);
      if (key !== areas) { player.setCalm(calmMap(cols, rows, next), now, areas !== ""); areas = key; }
    }
    // The picture eases into what the agents do; a still one takes it in at once and dissolves.
    const ease = moving() ? 1 - Math.exp(-passed / 1.1) : 1;
    if (!moving() && drawn && (mood.busy !== target.busy || mood.asking !== target.asking)) player.dissolve(now);
    for (const key of ["busy", "asking"] as const) { mood[key] += (target[key] - mood[key]) * ease; if (Math.abs(target[key] - mood[key]) < 0.01) mood[key] = target[key]; }
    mood.agents = options.settings.reactive ? options.agents ?? 0 : 0;
    const clock = new Date();
    mood.minutes = clock.getHours() * 60 + clock.getMinutes();
    player.draw(moving() ? (Date.now() / 1000) % 86400 : scene()?.poster ?? 0, mood, now);
    drawn = Boolean(factory);
    schedule();
  }

  function schedule(delay?: number) {
    window.clearTimeout(timer); window.cancelAnimationFrame(frame);
    if (!alive || options.paused || document.hidden || !factory) return;
    if (delay === undefined) {
      const target = goal();
      if (player.dissolving(seconds())) delay = SMOOTH_MS;
      else if (moving()) delay = document.hasFocus() ? FOCUSED_MS : UNFOCUSED_MS;
      else if (mood.busy !== target.busy || mood.asking !== target.asking) delay = SMOOTH_MS;
      // A still picture only looks around for text that moved; a preview has nothing left to do.
      else if (options.reading) delay = STILL_MS;
      else return;
    }
    timer = window.setTimeout(() => { frame = window.requestAnimationFrame(step); }, delay);
  }

  function load() {
    const next = scene();
    if ((next?.id ?? "") === wanted) return;
    wanted = next?.id ?? "";
    if (!next) { factory = null; return; }
    void next.load().then((module) => {
      if (!alive || wanted !== next.id) return;
      factory = module.default;
      fit(); applyTheme(!calmer.matches);
      schedule(0);
    }).catch(() => undefined);
  }

  // Colors are read once the new theme is in the page, which takes a frame after the setting changes.
  let recolor = 0;
  function refresh() {
    load();
    window.cancelAnimationFrame(recolor);
    recolor = window.requestAnimationFrame(() => {
      if (!alive || !factory) return;
      unmeasured = true;
      fit(); applyTheme(!calmer.matches);
      schedule(0);
    });
  }

  const wake = () => schedule(0);
  const resized = options.grid ? null : new ResizeObserver(() => { unmeasured = true; resizedAt = seconds(); schedule(cols ? SETTLE_MS + 10 : 0); });
  resized?.observe(host);
  // The cells follow the size of the window and the scale of the screen, even when the box stays as it is.
  const rescaled = () => { unmeasured = true; };
  window.addEventListener("resize", rescaled);
  document.addEventListener("visibilitychange", wake);
  calmer.addEventListener("change", wake);
  load();

  return {
    update(next) {
      const colors = (value: StageOptions) => JSON.stringify([value.mascot, value.backdrop, value.look, { ...value.settings, motion: null, reactive: null }]);
      const pace = (value: StageOptions) => JSON.stringify([value.settings.motion, value.settings.reactive, value.agents, value.asking, value.paused]);
      const restyled = colors(next) !== colors(options), paced = pace(next) !== pace(options);
      options = next;
      if (restyled) refresh(); else if (paced) schedule(0);
    },
    destroy() {
      alive = false;
      window.clearTimeout(timer); window.cancelAnimationFrame(frame); window.cancelAnimationFrame(recolor);
      resized?.disconnect();
      window.removeEventListener("resize", rescaled);
      document.removeEventListener("visibilitychange", wake);
      calmer.removeEventListener("change", wake);
    },
  };
}
