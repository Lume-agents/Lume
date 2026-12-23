import { blinking, drawMini } from "../mascot";
import { birds, cloud, moonOrSun, pine, shootingStar, smoke, stars, twinkle } from "../props";
import type { SceneFactory } from "../scene";
import { ACCENT, cellOf, clamp, dither, GLOW, hash, INK, noise1, noise2, ramp, sprite, type Surface } from "../surface";

/** Mountains behind mountains, mist in the valleys, a cabin with its fire lit and a telescope pointed at the moon. */

const telescope = sprite(`
  ..........66.
  .......66666.
  ....6666666..
  ..66666666...
  .6666666.....
  ..666.5......
  ......5......
  .....555.....
  ....5.5.5....
  ...5..5..5...
  ..5...5...5..
  ..5...5...5..`);

export default (function ridge({ cols, rows, dark, mascot, side = 0 }) {
  const scale = clamp(rows / 150, 0.5, 1.3), moon = { x: cols * 0.63, y: rows * 0.24, radius: clamp(rows * 0.085, 7, 14) };
  // Heights of each range, in rows from the top; peaks lean on the sides so the middle stays calm.
  const peaks = (x: number) => {
    const u = x / cols, sharp = (at: number, width: number, tall: number) => tall * Math.max(0, 1 - Math.abs(u - at) / width);
    const crest = Math.max(sharp(0.2, 0.24, 62), sharp(0.42, 0.2, 40), sharp(0.86, 0.26, 56), sharp(0.04, 0.16, 38));
    return rows * 0.62 - (crest + (noise1(x / 7, 3) - 0.5) * 9 + (noise1(x / 2.6, 4) - 0.5) * 3) * scale;
  };
  const hills = [
    { at: 0.6, sway: 20, wave: 46, seed: 21, tone: 2.2, trees: 2.4 },
    { at: 0.71, sway: 18, wave: 38, seed: 33, tone: 3, trees: 3.6 },
  ];
  const hill = (index: number, x: number) => {
    const { at, sway, wave, seed, trees } = hills[index];
    // Tree tops: small teeth along the crest.
    const tooth = Math.abs(((x + hash(Math.floor(x / 5), seed) * 2) % 5) - 2.5) / 2.5;
    return rows * at - (noise1(x / wave, seed) - 0.35) * sway * scale + tooth * trees - hash(Math.floor(x / 5), seed + 1) * trees;
  };
  const meadow = (x: number) => rows * 0.9 - (Math.abs(x / cols - 0.5) * 2) ** 2.4 * 24 * scale - (noise1(x / 24, 8) - 0.5) * 5;
  const wide = cols >= 120, cabinX = Math.round(cols * 0.8), cabinY = Math.round(meadow(cabinX + 12)) + 2, watcher = Math.round(side + (cols - side) * 0.2);

  function mist(surface: Surface, center: number, height: number, time: number, seed: number, strength: number) {
    for (let y = Math.round(center - height); y < center + height; y += 1) {
      const body = 1 - Math.abs(y - center) / height;
      for (let x = 0; x < cols; x += 1) {
        const level = (noise2(x / 34 - time * 0.035, y / 5, seed) - 0.42) * 2.4 * body * strength;
        if (level > 0) surface.light(x, y, cellOf(INK, dither(x, y, level)));
      }
    }
  }

  return {
    still(surface) {
      surface.z = 1;
      if (dark) stars(surface, rows * 0.55, 0.014, 41);
      moonOrSun(surface, moon.x, moon.y, moon.radius, dark);

      // The high range: faces turned to the light are brighter, and snow lies on the peaks.
      surface.z = 2;
      for (let x = 0; x < cols; x += 1) {
        const crest = Math.round(peaks(x));
        for (let y = crest; y < rows * 0.8; y += 1) {
          const down = y - crest, lean = x + (noise2(x / 9, y / 9, 6) - 0.5) * 9 + down * (x < moon.x ? -0.55 : 0.55);
          const lit = peaks(lean + 3) - peaks(lean - 3) < 0 === x < moon.x;
          const snow = down < (18 - (crest - rows * 0.2) * 0.42 + (noise1(x / 3, 12) - 0.5) * 9) * scale;
          const level = snow ? (lit ? 5 : 2.6) : (lit ? 2.6 : 1) * (1 - ramp(rows * 0.4, rows * 0.62, y));
          surface.set(x, y, cellOf(INK, snow ? Math.round(level) : dither(x, y, level)));
        }
      }

      // Wooded hills, each one fading into the mist at its feet.
      hills.forEach(({ tone }, index) => {
        surface.z = 4 + index * 2;
        for (let x = 0; x < cols; x += 1) {
          const crest = Math.round(hill(index, x));
          for (let y = crest; y < rows; y += 1) {
            const down = (y - crest) / (15 * scale);
            surface.set(x, y, cellOf(INK, down > 1 ? 0 : dither(x, y, (tone + 0.8) * (1 - down) ** 1.3)));
          }
        }
      });

      // The meadow in front, with pines on both sides.
      surface.z = 8;
      for (let x = 0; x < cols; x += 1) {
        const top = Math.round(meadow(x));
        for (let y = top; y < rows; y += 1) {
          const down = y - top;
          surface.set(x, y, cellOf(INK, down < 1 ? 5 : dither(x, y, 2.6 * (1 - down / (9 * scale)))));
          if (down > 3 && hash(x, y, 9) < 0.018) { surface.set(x, y, cellOf(INK, 4)); surface.set(x, y - 1, cellOf(INK, 3)); }
        }
      }
      const trees: Array<[number, number, number]> = wide
        ? [[0.0, 62, 2], [0.115, 50, 2], [0.055, 78, 3], [0.165, 27, 3], [0.94, 60, 2], [0.985, 84, 3], [0.7, 24, 2], [0.735, 36, 3]]
        : [[0.02, 50, 2], [0.12, 66, 3], [0.97, 60, 3]];
      trees.forEach(([at, height, tone], index) => {
        const x = Math.round(at * cols);
        pine(surface, x, Math.round(meadow(x)) + 2, Math.round(height * scale), x < moon.x ? 1 : -1, tone, index);
      });

      if (wide) {
        // The cabin.
        surface.z = 9;
        const x = cabinX, y = cabinY;
        surface.rect(x + 17, y - 32, 5, 12, cellOf(INK, 5)); surface.rect(x + 16, y - 33, 7, 2, cellOf(INK, 6));
        surface.shape([[x - 3, y - 14], [x + 6, y - 24], [x + 23, y - 24], [x + 29, y - 14]], cellOf(INK, 6));
        for (let row = y - 22; row < y - 14; row += 3) surface.rect(x - 2, row, 32, 1, (cx) => (surface.get(cx, row) ? 0 : -1));
        surface.rect(x, y - 13, 26, 13, cellOf(INK, 4));
        for (let row = y - 10; row < y; row += 3) surface.rect(x, row, 26, 1, cellOf(INK, 2));
        surface.rect(x + 4, y - 10, 6, 6, 0); surface.rect(x + 16, y - 10, 6, 10, 0);
      }
    },

    live(surface, time, mood) {
      surface.z = 1;
      if (dark) { twinkle(surface, 6, rows * 0.45, time, 51); shootingStar(surface, rows * 0.5, time, 4, 29); }
      else birds(surface, rows * 0.2, time, 9, 5);
      for (const index of [0, 1]) cloud(surface, -60 + ((index * 143 + 40 + time * (0.45 + index * 0.2)) % (cols + 110)), rows * (0.15 + index * 0.13), 38 + index * 16, index + 31, dark ? 1.2 : 2);
      surface.z = 3; mist(surface, rows * 0.58, 9 * scale, time, 71, dark ? 1.7 : 1.4);
      surface.z = 5; mist(surface, rows * 0.7, 8 * scale, time * 1.3 + 40, 72, dark ? 2.1 : 1.7);
      surface.z = 7; mist(surface, rows * 0.82, 7 * scale, time * 1.7 + 90, 73, dark ? 2.3 : 1.9);

      if (!wide) return;
      const x = cabinX, y = cabinY;
      surface.z = 9;
      smoke(surface, x + 19, y - 34, Math.round(38 * scale), time, (dark ? 1.4 : 0.9) + mood.busy * 0.5, 3);
      surface.z = 9;
      // The fire inside flickers, brighter while agents work.
      const flame = 5 + mood.busy * 2 + (hash(Math.floor(time * 3), 6) - 0.5) * 1.6;
      surface.rect(x + 4, y - 10, 6, 6, (cx, cy) => (cx === x + 6 || cy === y - 7 ? 0 : cellOf(dark ? ACCENT : INK, Math.round(dark ? flame : 2))));
      if (dark) for (let step = 0; step < 14; step += 1) for (let across = -2 - step * 0.4; across < 8 + step * 0.4; across += 1) surface.tint(x + 4 + across - step * 0.5, y + step * 0.6, ACCENT, 0.7 - step * 0.045);
      // The mascot and its telescope on the other hill.
      const ground = Math.round(meadow(watcher)) + 1;
      drawMini(surface, mascot, watcher, ground, { blink: blinking(time, 3) || mood.busy + mood.asking < 0.1 });
      surface.sprite(telescope, watcher + 10, Math.round(meadow(watcher + 15)) - 11);
      if (mood.asking > 0.5 && Math.floor(time * 2) % 2) surface.rect(watcher + 3, ground - 15, 2, 4, cellOf(GLOW, 8));
    },
  };
}) satisfies SceneFactory;
