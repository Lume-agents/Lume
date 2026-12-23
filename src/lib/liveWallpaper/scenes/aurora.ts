import { blinking, drawMini } from "../mascot";
import { pine, shootingStar, smoke, stars, twinkle } from "../props";
import type { SceneFactory } from "../scene";
import { ACCENT, cellOf, clamp, dither, GLOW, hash, INK, noise1, noise2, ramp, sprite, type Surface } from "../surface";

/** Northern lights over snow and a frozen lake. They burn higher while agents work. */

const igloo = sprite(`
  ...........6666666............
  ........6666_666_6666.........
  ......666_6666666_66666.......
  .....6666666_6666666_666......
  ....______________________....
  ...66666_6666666_6666666_66...
  ..6666666666_6666666_6666666..
  ..666_6666666666_66666666_66..
  .____________________________.
  .66666_66666fffffff666_666666.
  .6666666666fffffffff66666_666.
  .666_66666fffffffffff66666666.
  __________fffffffffff_________
  6666666_66fffffffffff666_66666
  6_66666666fffffffffff66666666_
  6666_66666fffffffffff6_6666666`);

export default (function aurora({ cols, rows, dark, mascot }) {
  const shore = Math.round(rows * 0.72), scale = clamp(rows / 150, 0.55, 1.2), wide = cols >= 120;
  const iglooX = Math.round(cols * (wide ? 0.75 : 0.62));
  const snow = (x: number, layer: number) => layer === 0
    ? shore - (10 + noise1(x / 42, 3) * 17 + noise1(x / 11, 4) * 3) * scale
    : shore + 1 - (Math.max(0, Math.abs(x / cols - 0.45) * 2 - 0.34) ** 1.2 * 22 + noise1(x / 30, 7) * 5) * scale;
  const bank = (x: number) => Math.round(rows * 0.9 + (noise1(x / 36, 12) - 0.5) * 9 * scale - Math.max(0, Math.abs(x / cols - 0.5) * 2 - 0.55) * 26 * scale);
  const curtains = [
    { base: 0.5, sway: 0.09, tall: 0.46, seed: 5, power: 1, drift: 0.035 },
    { base: 0.38, sway: 0.12, tall: 0.36, seed: 19, power: 0.72, drift: -0.025 },
    { base: 0.58, sway: 0.07, tall: 0.3, seed: 41, power: 0.5, drift: 0.02 },
  ];

  /** Light of every curtain at each column: where it starts, how high and how strong it burns. */
  function lights(time: number, busy: number) {
    return curtains.map((curtain) => Array.from({ length: cols }, (_, x) => {
      const u = x / cols, wave = time * curtain.drift;
      const base = rows * (curtain.base + (noise1(u * 3.1 + wave, curtain.seed) - 0.5) * curtain.sway * 3 + Math.sin(u * 7 + wave * 4 + curtain.seed) * curtain.sway * 0.35);
      const fold = noise1(u * 9 - wave * 2.2, curtain.seed + 1), ray = noise1(x / 2.3 + wave * 5, curtain.seed + 2);
      const strength = curtain.power * ramp(0.28, 0.72, fold) * (0.5 + ray * 0.75) * (0.72 + busy * 0.42);
      return { base, tall: rows * curtain.tall * (0.55 + noise1(u * 13 + wave, curtain.seed + 3) * 0.7), strength };
    }));
  }

  // Sharp at the bottom, fading as it climbs.
  const body = Float32Array.from({ length: 101 }, (_, step) => (step < 6 ? (step / 100 + 0.05) / 0.11 : (1 - step / 100) ** 1.55));
  const snowline = shore + 2, sky = new Uint8Array(cols * snowline);
  let skyAt = "";
  /** The curtains fold slowly: they are worked out three times a second and kept in between. */
  function paintLights(surface: Surface, time: number, busy: number) {
    const slow = Math.floor(time * 3) / 3, at = `${slow} ${busy}`;
    if (at !== skyAt) {
      skyAt = at;
      sky.fill(0);
      const all = lights(slow, busy);
      for (let x = 0; x < cols; x += 1) {
        const turn = 0.34 + (hash(x, 3) - 0.5) * 0.2;
        for (let y = 0; y < snowline; y += 1) {
          let level = 0, height = 0;
          for (const curtain of all) {
            const { base, tall, strength } = curtain[x], up = (base - y) / tall;
            if (up < 0 || up > 1) continue;
            const light = strength * body[(up * 100) | 0];
            if (light > level) height = up;
            level = Math.max(level, light + level * 0.25);
          }
          if (level > 0.03) sky[y * cols + x] = cellOf(height > turn ? GLOW : ACCENT, dither(x, y, level * (dark ? 6.4 : 4.6)));
        }
      }
    }
    for (let y = 0, index = 0; y < snowline; y += 1) for (let x = 0; x < cols; x += 1, index += 1) if (sky[index]) surface.light(x, y, sky[index]);
  }
  // Snow drifted over the ice, where nothing is reflected.
  const drifts = new Float32Array(cols * rows);
  for (let y = snowline; y < rows; y += 1) for (let x = 0; x < cols; x += 1) drifts[y * cols + x] = noise2(x / 21, y / 1.3, 17);

  return {
    still(surface) {
      surface.z = 1;
      if (dark) stars(surface, shore, 0.017, 91);
      // Snowy hills, lit along the crest.
      for (const layer of [0, 1]) {
        surface.z = 3 + layer;
        for (let x = 0; x < cols; x += 1) {
          const top = Math.round(snow(x, layer));
          for (let y = top; y <= shore + 1; y += 1) {
            const down = y - top, ripple = noise2(x / 13, y / 2.4, 8 + layer);
            surface.set(x, y, cellOf(INK, down < 1 ? 4 + layer * 2 : dither(x, y, Math.max(layer * 1.1, (3 + layer * 1.6) * (1 - down / (14 * scale))) * (ripple > 0.62 ? 0.4 : 1))));
          }
        }
        if (layer === 0) for (let index = 0; index < cols / 9; index += 1) {
          const x = (index + hash(index, 14)) * 9, near = Math.abs(x / cols - 0.5) * 2;
          if (hash(index, 15) < 0.35 + near * 0.5) pine(surface, x, snow(x, 0) + 3, Math.round((9 + hash(index, 16) * 9) * scale), 1, 2, index);
        }
      }

      // The near bank, big pines and the igloo.
      surface.z = 8;
      for (let x = 0; x < cols; x += 1) for (let y = bank(x); y < rows; y += 1) { const down = y - bank(x); surface.set(x, y, cellOf(INK, down < 2 ? 6 : dither(x, y, 4.4 * (1 - down / (20 * scale)) * (noise2(x / 15, y / 2.6, 31) > 0.64 ? 0.35 : 1)))); }
      const trees: Array<[number, number]> = wide ? [[0.015, 70], [0.13, 44], [0.07, 88], [0.18, 24], [0.985, 78], [0.93, 52]] : [[0.03, 60], [0.96, 56]];
      trees.forEach(([at, tall], index) => pine(surface, Math.round(at * cols), bank(Math.round(at * cols)) + 3, Math.round(tall * scale), at < 0.5 ? 1 : -1, 3, index + 40));
      surface.z = 9;
      const ground = bank(iglooX + 14) + 4;
      surface.ellipse(iglooX + 15, ground, 21, 3, cellOf(INK, 6));
      surface.sprite(igloo, iglooX, ground - 16);
      if (!dark) for (let y = ground - 7; y < ground; y += 1) for (let x = iglooX + 9; x < iglooX + 22; x += 1) if (surface.get(x, y) > 8) surface.set(x, y, cellOf(INK, 7));
    },

    live(surface, time, mood) {
      surface.z = 1;
      if (dark) { twinkle(surface, 6, shore * 0.7, time, 93); shootingStar(surface, shore * 0.7, time, 95, 31); }
      surface.z = 2;
      paintLights(surface, time, mood.busy);

      // The ice keeps a blurred, broken copy of the sky.
      surface.z = 5;
      for (let y = shore + 2; y < rows; y += 1) {
        const depth = y - shore - 2, source = shore - 6 - Math.round(depth * 3.1 + 14 * scale), wobble = Math.round(Math.sin(y * 1.7) * 1.4);
        for (let x = 0; x < cols; x += 1) {
          const cell = surface.get(x + wobble, source), streak = drifts[y * cols + x];
          if (streak > 0.7) surface.set(x, y, cellOf(INK, depth > 3 ? 2 : 1));
          else if (cell > 8 && streak > 0.24 && y % 2) surface.set(x, y, cell - Math.min(((cell - 1) % 8), 1));
        }
      }

      const ground = bank(iglooX + 14) + 4;
      if (dark) {
        // Warm light spilling from the door.
        surface.z = 9;
        const fire = 0.75 + (noise1(time * 2.4, 3) - 0.5) * 0.3 + mood.busy * 0.15;
        for (let step = 0; step < 10; step += 1) for (let x = iglooX + 9 - step * 0.8; x < iglooX + 22 + step * 0.8; x += 1) surface.tint(x, ground + step, ACCENT, fire * (0.95 - step * 0.085), 0.3);
      }
      surface.z = 8;
      smoke(surface, iglooX + 15, ground - 17, Math.round(28 * scale), time, 0.9 + mood.busy * 0.6, 33, 0.2);
      surface.z = 10;
      drawMini(surface, mascot, iglooX - 14, ground + 2, { blink: blinking(time, 7) || mood.busy + mood.asking < 0.1, flip: true });
      if (mood.asking > 0.5 && Math.floor(time * 2) % 2) surface.rect(iglooX - 10, ground - 12, 2, 4, cellOf(ACCENT, 8));
    },
  };
}) satisfies SceneFactory;
