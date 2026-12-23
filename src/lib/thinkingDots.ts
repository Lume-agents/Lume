/**
 * What an agent is doing, drawn on a small board of round lights: the thinking animation of a conversation. Each
 * drawing is a pure function of a light's place and the time, so changing from one to the next only has to choose, light
 * by light, which of the two to show. Nothing here touches the DOM.
 */
import type { ActivityThinkingState } from "./activityPresentation";
import { clamp, hash, noise2 } from "./liveWallpaper/surface";

/** Lights on each side of the board. */
export const BOARD = 13;
const MIDDLE = (BOARD - 1) / 2;
/** A change of drawing takes this long, in seconds. */
export const CHANGE_SECONDS = 0.45;

/** How lit a light is, from 0 to 1, `time` seconds in. */
type Drawing = (x: number, y: number, time: number) => number;

const wrap = (value: number, size: number) => ((value % size) + size) % size;
/** Lit along a trail behind a head that moves on: 1 at the head, 0 from `length` on. */
const trail = (behind: number, length: number) => (behind >= 0 && behind < length ? (1 - behind / length) ** 1.4 : 0);

/** A globe lit from a side that keeps turning, breathing in and out. */
const thinking: Drawing = (x, y, time) => {
  const radius = 5.55 + Math.sin(time * 1.7) * 0.6, dx = (x - MIDDLE) / radius, dy = (y - MIDDLE) / radius, flat = dx * dx + dy * dy;
  if (flat > 1) return 0;
  const angle = time * 1.15, lit = dx * Math.cos(angle) * 0.72 + dy * Math.sin(angle) * 0.72 + Math.sqrt(1 - flat) * 0.5;
  return clamp(0.12 + lit * 0.95 + (noise2(x * 0.45 + time * 0.8, y * 0.45, 7) - 0.5) * 0.5, 0.1);
};

/** Two sparks chase each other around a core that beats. */
const running: Drawing = (x, y, time) => {
  const dx = x - MIDDLE, dy = y - MIDDLE, away = Math.hypot(dx, dy);
  if (away <= 2.3) return 0.35 + 0.65 * Math.max(0, Math.sin(time * 5.2 - away * 0.9)) ** 2;
  if (Math.abs(away - 5.25) > 0.75) return 0;
  const around = wrap(time * 0.62 - Math.atan2(dy, dx) / (2 * Math.PI), 0.5);
  return Math.max(0.12, trail(around, 0.38));
};

const FINDS = [[4, 3], [9, 4], [3, 8], [8, 9], [6, 10]];
/** A radar: the beam goes around and what it passes over lights up. */
const searching: Drawing = (x, y, time) => {
  const dx = x - MIDDLE, dy = y - MIDDLE, away = Math.hypot(dx, dy);
  if (away > 6.1) return 0;
  const behind = wrap(time * 0.48 - Math.atan2(dy, dx) / (2 * Math.PI), 1);
  if (FINDS.some(([left, top]) => left === x && top === y)) return Math.max(0.24, trail(behind, 0.85));
  return Math.max(away > 5.3 ? 0.3 : 0, away < 5.3 ? trail(behind, 0.26) * 0.9 : 0, away < 0.6 ? 1 : 0);
};

const LINES = [10, 7, 9, 5, 8];
/** A page being read: the eye follows one line after the other. */
const reading: Drawing = (x, y, time) => {
  const row = (y - 2) / 2, left = 1;
  if (!Number.isInteger(row) || row < 0 || row > 4 || x < left || x > left + LINES[row]) return 0;
  const total = LINES.reduce((sum, length) => sum + length + 3, 0) + 6, eye = wrap(time * 15, total);
  const start = LINES.slice(0, row).reduce((sum, length) => sum + length + 3, 0), behind = eye - start - (x - left);
  return Math.max(behind >= 0 ? 0.48 : 0.22, trail(behind, 7));
};

/** Text being written behind a cursor; a full page moves up. */
const writing: Drawing = (x, y, time) => {
  const width = 11, typed = time * 13, line = Math.floor(typed / width), column = Math.floor(typed % width);
  const slot = Math.floor((y - 1) / 3), part = wrap(y - 1, 3), now = Math.min(line, 3), place = x - 1;
  if (y < 1 || part > 1 || place < 0 || place >= width || slot > now) return 0;
  if (slot === now && place >= column) return place === column ? 1 : 0;
  // Letters and spaces of a line stay the same while it moves up.
  const written = line - now + slot;
  if (hash(place, written, 3) < 0.2 || (part === 0 && hash(place, written, 11) > 0.45)) return 0;
  return slot === now ? 0.75 : 0.45;
};

/** Loose pieces come together into a block, which comes apart again. */
const editing: Drawing = (x, y, time) => {
  const dx = Math.abs(x - MIDDLE), dy = Math.abs(y - MIDDLE), turn = wrap(time, 3.4), own = hash(x, y, Math.floor(time / 3.4));
  const inside = dx + dy <= 5.2, arrives = own * 1.3, leaves = 2.2 + hash(x, y, 5) * 0.9;
  if (!inside) return own > 0.86 ? 0.45 * Math.max(0, 1 - turn / 0.9) + 0.45 * clamp((turn - 2.7) / 0.6) : 0;
  if (turn < arrives || turn > leaves) return 0.07;
  return Math.max(dx + dy > 4 ? 0.75 : 0.42, 1 - (turn - arrives) / 0.35);
};

const CHECK = [[2, 7], [3, 8], [4, 9], [5, 8], [6, 7], [7, 6], [8, 5], [9, 4], [10, 3]];
/** Checks fill in one by one until the whole thing passes. */
const testing: Drawing = (x, y, time) => {
  const turn = wrap(time, 3.6);
  if (turn < 2.2) {
    const column = Math.floor((x - 1) / 4), row = Math.floor((y - 1) / 4);
    if (x < 1 || y < 1 || column > 2 || row > 2 || (x - 1) % 4 > 2 || (y - 1) % 4 > 2) return 0;
    const since = turn - (row * 3 + column) * 0.22;
    return since < 0 ? 0.13 : Math.max(0.55, 1 - since * 1.6);
  }
  const step = CHECK.findIndex(([left, top]) => x === left && (y === top || y === top + 1)), since = (turn - 2.2) * 26 - step;
  return step < 0 || since < 0 ? 0 : turn > 3.35 ? 0.4 : Math.max(0.8, 1 - since * 0.03);
};

/** A list whose items are taken one at a time. */
const planning: Drawing = (x, y, time) => {
  const row = Math.floor((y - 1) / 4), top = (y - 1) % 4, turn = wrap(time * 0.85, 4), since = turn - row;
  if (y < 1 || x < 1 || row > 2 || top > 2) return 0;
  const done = since >= 0.75, now = since >= 0 && !done;
  if (x <= 3) return x === 2 && top === 1 ? (done ? 1 : now ? 0.5 + 0.5 * Math.sin(time * 9) : 0) : done ? 0.75 : now ? 0.85 : 0.28;
  if (top !== 1 || x < 5 || x > [11, 9, 10][row]) return 0;
  return done ? 0.5 : now ? (x - 5 <= (since / 0.75) * 8 ? 1 : 0.22) : 0.22;
};

const NODES = [[2, 2], [10, 3], [6, 6], [2, 10], [10, 10]];
const LINKS = [[0, 2], [2, 1], [2, 4], [3, 2], [0, 3]];
/** Points that pass messages along the lines between them. */
const connecting: Drawing = (x, y, time) => {
  let lit = 0;
  LINKS.forEach(([from, to], index) => {
    const [x1, y1] = NODES[from], [x2, y2] = NODES[to], long = Math.hypot(x2 - x1, y2 - y1), along = ((x - x1) * (x2 - x1) + (y - y1) * (y2 - y1)) / long;
    if (along < 0 || along > long || Math.abs((x - x1) * (y2 - y1) - (y - y1) * (x2 - x1)) / long > 0.5) return;
    lit = Math.max(lit, 0.17, trail(wrap(time * 7.5 + index * 4.7, 15) - along, 3.2));
  });
  for (const [index, [left, top]] of NODES.entries()) {
    const near = Math.abs(x - left) + Math.abs(y - top);
    if (near <= 1) lit = Math.max(lit, (near ? 0.45 : 0.8) + 0.3 * Math.sin(time * 3.2 + index * 1.9));
  }
  return clamp(lit);
};

const drawings: Record<ActivityThinkingState, Drawing> = {
  breathing: thinking, working: running, searching, listening: reading, composing: writing, shaping: editing, solving: testing, weaving: planning, connecting,
};

/** Whether a place of the square board has a light: its corners are cut, so it reads as round. */
export const hasLight = (x: number, y: number) => Math.hypot(x - MIDDLE, y - MIDDLE) <= MIDDLE + 1.7;

/** How lit each light is. While `change` goes from 0 to 1, more and more of them show `state` instead of `before`. */
export function dotBoard(state: ActivityThinkingState, time: number, before: ActivityThinkingState = state, change = 1): Float32Array {
  const lights = new Float32Array(BOARD * BOARD);
  for (let y = 0; y < BOARD; y++) {
    for (let x = 0; x < BOARD; x++) {
      if (hasLight(x, y)) lights[y * BOARD + x] = clamp(drawings[change < 1 && hash(x, y, 29) > change ? before : state](x, y, time));
    }
  }
  return lights;
}
