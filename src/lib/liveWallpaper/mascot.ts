import type { MascotVariant } from "$lib/effortMood";
import { cellOf, MASCOT, sprite, type Sprite, type Surface } from "./surface";

/**
 * Lume's mascot, cell by cell the same drawing as EffortMascot. Letters: k outline, d dark, b body, s shade,
 * l light, h highlight, e eye, p pupil.
 */
const art = (rows: string) => sprite(rows, "kdbslhep");

const newHead = `
  .hhhhhhhhhhhhh..
  sllllllllllllll.
  sllllllllllllll.
  sllllllllllllll.
  sllllllleeeelll.
  sllllllleepplll.
  sllllllleepplll.
  sllllllleeeellll
  slllllllllllllll
  slllllllllllllll
  sllllllllllllll.
  s...kkkkkkkkkkkk`;
const newBody = `
  sddbbbbbbbbeb...
  sddbbbbbbbbbb...
  sddbbbbbbbbbb...
  dddbbbbbbbbbb...
  dddbbbbbbbbbb...
  .ddbbbbbbbbbb...`;
const classicHead = `
  ..........bbbbbbbbbbb...
  ..........bbbbbbbbbbb...
  ..........bbbbbbbbbbbbbb
  .......bbbbbbbbbbbeekbbb
  .......bbbbbbbbbbbeekbbb
  .......bbbbbbbbbbbeeebbb
  .......bbbbbbbbbbbbbbbbb
  .......bbbbbbbbbbbbbdddd
  ....bbbbbbbbbbbbbbbbdddd
  b...bbblllbbbbbbbbbbbbbb`;
const classicBody = `
  bbbbbbblllbbbbb.........
  bbbbbbbllllllll.........
  bbbbbbbllllllllb........
  ..bbbbbllllllllb........
  ..bbbbbbbbbbbbbb........`;

interface Figure { stand: Sprite; sit: Sprite; nap: Sprite; cheer: Sprite; /** Eye box inside a pose, from its top left. */ eye: [number, number, number, number]; /** Where the arm leaves the body, from the bottom left of the sitting pose. */ arm: [number, number] }

const figures: Record<MascotVariant, Figure> = {
  new: {
    stand: art(`${newHead}${newBody}
      ..bbbb..bbbb....
      ..bbbb..bbbb....
      ..kkkk..kkkk....`),
    sit: art(`${newHead}${newBody}
      ..bbbbbbbbbbbbb.
      ..bbbbbbbbbbbbb.
      ...........bbbb.
      ...........bbbb.
      ...........kkkkk`),
    nap: art(`
      ....hhhhhhhhhhhhh..
      ...sllllllllllllll.
      ...sllllllllllllll.
      ...sllllllllllllll.
      ...slllllllkllkllll
      ...sllllllllkklllll
      ...slllllllllllllll
      ...sllllllllllllll.
      ...s...kkkkkkkkkkkk
      ..bsbbbbbbbbbbbbbb.
      ..bbbbbbbbbbbbbbbb.
      ddbbbbbbbbbbbbbbbb.
      ddbbbbbbbbbbbbbbbb.
      ddbbbbbbbbbbbkkkkb.`),
    cheer: art(`
      .....hhhhhhhhhhhhh.....
      ....sllllllllllllll....
      ....sllllllllllllll....
      ....sllllllllllllll....
      ....sllllllleeeelll..hh
      hh..sllllllleepplll..ss
      ss..sllllllleepplll..ss
      ss..sllllllleeeellll.ss
      .ss.slllllllllllllllss.
      .ss.slllllllllllllllss.
      .ss.sllllllllllllll.ss.
      ..sss...kkkkkkkkkkkks..
      ...ssddbbbbbbbbebss....
      ...ssddbbbbbbbbbbss....
      .....ddbbbbbbbbbb......
      .....ddbbbbbbbbbb......
      .....ddbbbbbbbbbb......
      .....ddbbbbbbbbbb......
      ......bbbb..bbbb.......
      ......bbbb..bbbb.......
      ......kkkk..kkkk.......`),
    eye: [8, 4, 4, 4],
    arm: [12, 8],
  },
  classic: {
    stand: art(`${classicHead}
      bbbbbbblllbbbbb.........
      bbbbbbbllllllll.........
      bbbbbbbllllllllbbbb.....
      ..bbbbbllllllllbbbb.....
      ..bbbbbbbbbbbbbbbbb.....
      ....bbb...bbbbbbbbb.....
      ....bbb...bbbb..........
      ....bbb...bbbb..........
      ....bbb...bbbb..........
      ....bbbkk.bbbbk.........
      ....kkkkk.kkkkk.........`),
    sit: art(`${classicHead}${classicBody}
      ....bbbbbbbbbbbbbb......
      ....bbbbbbbbbbbbbb......
      ..............bbbb......
      ..............bbbb......
      ..............kkkkk.....`),
    nap: art(`
      ..........bbbbbbbbbbb...
      ..........bbbbbbbbbbb...
      ..........bbbbbbbbbbbbbb
      .......bbbbbbbbbbbbbbbbb
      .......bbbbbbbbbbbkkkkbb
      .......bbbbbbbbbbbbbbbbb
      .......bbbbbbbbbbbbbbbbb
      ....bbbbbbbbbbbbbbbbdddd
      b...bbblllbbbbbbbbbbdddd
      bbbbbbblllllbbbbbbbbbbbb
      bbbbbbblllllllbbbbbbbb..
      ..bbbbbbbbbbbbbbbbbbbbb.
      ..kkkkkkkkkkkkkkkkkkkkk.`),
    cheer: art(`
      ..........bbbbbbbbbbb...
      ..........bbbbbbbbbbb...
      ..........bbbbbbbbbbbbbb
      .......bbbbbbbbbbbeekbbb
      .......bbbbbbbbbbbeekbbb
      .......bbbbbbbbbbbeeebbb
      .......bbbbbbbbbbbbbbbbb
      .......bbbbbbbbbbbbbdddd
      ....bbbbbbbbbbbbbbbbdddd
      b...bbblllbbbbbbbbbbbbbb
      bbbbbbblllbbbbb..bb.....
      bbbbbbbllllllllbbbb.....
      bbbbbbbllllllllbb.......
      ..bbbbbllllllllb........
      ..bbbbbbbbbbbbbb........
      ....bbb...bbbb..........
      ....bbb...bbbb..........
      ....bbb...bbbb..........
      ....bbb...bbbb..........
      ....bbbkk.bbbbk.........
      ....kkkkk.kkkkk.........`),
    eye: [18, 3, 3, 3],
    arm: [15, 8],
  },
};

export type MascotPose = "stand" | "sit" | "nap" | "cheer";

export function mascotSize(variant: MascotVariant, pose: MascotPose): [number, number] {
  const { width, height } = figures[variant][pose];
  return [width, height];
}

/** The box of the open eye inside a pose, from its top left: left, top, width, height. */
export function mascotEye(variant: MascotVariant, pose: "stand" | "sit" | "cheer"): [number, number, number, number] {
  const [x, y, width, height] = figures[variant].eye;
  return [x + (pose === "cheer" && variant === "new" ? 4 : 0), y, width, height];
}

/** Draws the mascot with its feet (or its seat's front) on row `ground` and its back at column `x`. */
export function drawMascot(surface: Surface, variant: MascotVariant, pose: MascotPose, x: number, ground: number, options: { blink?: boolean; flip?: boolean; /** How far the typing arm is lifted, in cells. */ typing?: number } = {}) {
  const figure = figures[variant], body = figure[pose], top = Math.round(ground) - body.height;
  surface.sprite(body, x, top, options.flip);
  if (options.blink && pose !== "nap") {
    const [ex, ey, width, height] = mascotEye(variant, pose), left = options.flip ? body.width - ex - width : ex;
    surface.rect(x + left, top + ey, width, height, cellOf(MASCOT, variant === "new" ? 5 : 3));
    surface.rect(x + left, top + ey + height - 2, width, 1, cellOf(MASCOT, 1));
  }
  if (options.typing !== undefined && pose === "sit") {
    const [ax, ay] = figure.arm, y = Math.round(ground) - ay - options.typing;
    surface.rect(x + ax, y, 6, 2, cellOf(MASCOT, variant === "new" ? 2 : 3));
  }
}

const minis: Record<MascotVariant, Sprite> = {
  new: art(`
    .hhhhhhh.
    slllllll.
    sllleell.
    slllepll.
    slllllll.
    skkkkkkk.
    .dbbbbb..
    .dbbbbb..
    ..bb.bb..`),
  classic: art(`
    ....bbbbb.
    ....bbbepb
    ....bbbbbb
    b..bbbbb..
    bbbbllbb..
    .bbbllb...
    ..bb.bb...
    ..kk.kk...`),
};
/** The mascot far away: nine cells tall, for boats, hills and doorsteps. */
export function drawMini(surface: Surface, variant: MascotVariant, x: number, ground: number, options: { blink?: boolean; flip?: boolean } = {}) {
  const body = minis[variant], top = Math.round(ground) - body.height;
  surface.sprite(body, x, top, options.flip);
  if (!options.blink) return;
  const [ex, ey, width] = variant === "new" ? [4, 2, 2] : [7, 1, 2], left = x + (options.flip ? body.width - ex - width : ex);
  if (variant === "new") surface.rect(left, top + ey, width, 1, cellOf(MASCOT, 5));
  surface.rect(left, top + ey + (variant === "new" ? 1 : 0), width, 1, cellOf(MASCOT, 1));
}

/** Eyes shut for a moment every few seconds, never on a fixed beat. */
export const blinking = (time: number, seed = 0) => { const beat = Math.floor(time / 0.25); const slot = Math.floor(beat / 17); return beat % 17 === (slot * 7 + seed) % 13; };

const zee = sprite(`
  5555
  __5_
  _5__
  5555`);
const smallZee = sprite(`
  444
  _4_
  444`);
/** Two letters rising from a sleeping head. */
export function drawSnore(surface: Surface, x: number, y: number, time: number) {
  const step = Math.floor(time / 0.9) % 4;
  if (step > 0) surface.sprite(smallZee, x + step, y - step);
  if (step > 1) surface.sprite(zee, x + 4 + step, y - 6 - step);
}
