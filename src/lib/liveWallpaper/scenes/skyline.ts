import { drawMascot, mascotEye, mascotSize } from "../mascot";
import { birds, cloud, moonOrSun, shootingStar, stars, twinkle } from "../props";
import type { SceneFactory } from "../scene";
import { ACCENT, cellOf, clamp, dither, GLOW, hash, INK, noise1, sprite, Surface, toneOf } from "../surface";

/** A city across the water. Windows go on and off, cars cross the bridge, and someone very large is behind the towers. */

const sign = sprite(`
  h....h..h.h...h.hhhh
  h....h..h.hh.hh.h...
  h....h..h.h.h.h.hhh.
  h....h..h.h...h.h...
  hhhh.hhhh.h...h.hhhh`);
const tank = sprite(`
  ....5....
  ..55555..
  .5555555.
  555555555
  5_5_5_5_5
  555555555
  555555555
  .5.....5.
  .5.....5.`);
const airship = sprite(`
  ............5555555555555...........
  .......5555555555555555555555.......
  44..5555555555555555555555555555....
  444.555555555555555555555555555555..
  _444__________________________555555
  __444________________________5555555
  _444__________________________555555
  444.555555555555555555555555555555..
  44..5555555555555555555555555555....
  .......5555555555555555555555.......
  ............5555555555555...........
  ...............6666666..............
  ...............6_6_6_6..............
  ................66666...............`);

interface Pane { x: number; y: number; w: number; h: number; seed: number; tone: number }

export default (function skyline({ cols, rows, dark, mascot }) {
  const water = rows - clamp(Math.round(rows * 0.19), 10, 30);
  const deck = water - 8;
  const panes: Pane[] = [];
  const beacons: Array<[number, number, number]> = [];
  const giantX = Math.round(cols * 0.29), giantTop = water - Math.round(clamp(rows * 0.5, 40, 74));
  const signX = cols - 58;
  let signY = 0;
  // The giant is made of dots like everything else, twice the size: outline carved, eye bright at night and dark by day.
  const giantTones = [0, 2, 3, 3, 4, 6, 3, 3], giantEye = dark ? 8 : 0, giantPupil = dark ? 0 : 8;

  /** One tower: its body hides what is behind, its windows are carved out or lit. */
  function tower(surface: Surface, x: number, width: number, height: number, tone: number, seed: number, lit: number, pitch: [number, number] = [3, 4], outline = 0) {
    const top = water - height;
    surface.rect(x, top, width, height, tone ? cellOf(INK, tone) : 0);
    if (outline) { surface.rect(x, top, width, 1, cellOf(INK, outline)); surface.rect(x, top, 1, height, cellOf(INK, outline)); surface.rect(x + width - 1, top, 1, height, cellOf(INK, outline)); }
    const across = Math.floor((width - 3) / pitch[0]), inset = Math.floor((width - (across * pitch[0] - (pitch[0] - 2))) / 2);
    for (let row = 0; top + 4 + row * pitch[1] < water - 6; row += 1) {
      for (let column = 0; column < across; column += 1) {
        const pane = { x: x + inset + column * pitch[0], y: top + 4 + row * pitch[1], w: 2, h: 2, seed: seed * 131 + row * 17 + column, tone: lit };
        surface.rect(pane.x, pane.y, pane.w, pane.h, tone ? 0 : cellOf(INK, dark ? 1 : 3));
        panes.push(pane);
      }
    }
    return top;
  }

  return {
    still(surface) {
      panes.length = 0; beacons.length = 0;
      surface.z = 1;
      if (dark) stars(surface, water - 20, 0.012, 21);
      moonOrSun(surface, cols * 0.62, rows * 0.24, clamp(cols * 0.045, 6, 11), dark);

      // Far blocks, only haze.
      surface.z = 3;
      for (let x = 0; x < cols; x += 1) {
        const block = Math.floor(x / 7), tall = (16 + hash(block, 3) * 24 + noise1(x / 60, 5) * 18) * clamp(rows / 150, 0.5, 1.1);
        for (let y = Math.round(water - tall); y < water; y += 1) surface.set(x, y, cellOf(INK, dither(x, y, 0.45 + (1.1 * (water - y)) / tall)));
      }

      // Middle blocks.
      surface.z = 5;
      for (let x = Math.round(cols * 0.1), index = 0; x < cols * 0.92; index += 1) {
        const width = 11 + Math.floor(hash(index, 11) * 10), middle = 1 - Math.abs(x / cols - 0.52) * 1.2;
        const tall = Math.round((20 + hash(index, 12) * 30) * (1.25 - middle * 0.55) * clamp(rows / 150, 0.55, 1.1));
        const top = tower(surface, x, width, tall, 2 + (index % 2), index + 40, 5, [3, 4]);
        if (hash(index, 13) < 0.3) { surface.rect(x + (width >> 1), top - 7, 1, 7, cellOf(INK, 3)); beacons.push([x + (width >> 1), top - 8, index]); }
        else if (hash(index, 14) < 0.5) surface.rect(x + 2, top - 2, width - 4, 2, cellOf(INK, 2 + (index % 2)));
        x += width + 1 + Math.floor(hash(index, 15) * 3);
      }

      // Towers close by frame both sides.
      surface.z = 7;
      const scale = clamp(rows / 150, 0.5, 1.15), narrow = cols < 130;
      const near: Array<[number, number, number]> = narrow
        ? [[-6, 20, 62], [cols - 16, 22, 74]]
        : [[-4, 21, 70], [18, 17, 92], [36, 22, 52], [cols - 62, 27, 60], [cols - 34, 19, 98], [cols - 14, 20, 74]];
      near.forEach(([x, width, tall], index) => {
        const top = tower(surface, x, width, Math.round(tall * scale), 0, index + 200, 7, [4, 5], 4);
        if (index === 1) { surface.rect(x + 8, top - 13, 1, 13, cellOf(INK, 4)); surface.rect(x + 6, top - 5, 5, 1, cellOf(INK, 4)); beacons.push([x + 8, top - 14, 90]); }
        if (index === 2) surface.sprite(tank, x + 7, top - 9);
        if (index === 3) { signY = top - 9; for (const post of [4, width - 6]) surface.rect(x + post, top - 3, 1, 3, cellOf(INK, 4)); }
        if (index === 4) { surface.rect(x + 9, top - 18, 1, 18, cellOf(INK, 4)); beacons.push([x + 9, top - 19, 91]); }
      });

      // The bridge: deck, two towers and the cables between them.
      if (!narrow) {
        surface.z = 8;
        const pillars = [Math.round(cols * 0.35), Math.round(cols * 0.68)], high = Math.round(30 * scale);
        surface.rect(0, deck, cols, 2, cellOf(INK, 5));
        surface.rect(0, deck + 3, cols, 1, (x) => (x % 4 < 2 ? cellOf(INK, 3) : -1));
        for (const x of pillars) {
          surface.rect(x - 3, deck - high, 2, high + 8, cellOf(INK, 6)); surface.rect(x + 2, deck - high, 2, high + 8, cellOf(INK, 6));
          for (const y of [deck - high + 2, deck - high + 12]) surface.rect(x - 1, y, 3, 2, cellOf(INK, 6));
        }
        const [left, right] = pillars;
        for (let x = 0; x < cols; x += 1) {
          const middle = x >= left && x <= right, t = middle ? (x - left) / (right - left) : x < left ? 1 - (left - x) / (left * 1.05) : 1 - (x - right) / ((cols - right) * 1.05);
          const y = middle ? deck - high + 2 + (high - 6) * 4 * t * (1 - t) : deck - high + 2 + (high - 4) * (1 - t) ** 0.8;
          if (y < deck) surface.set(x, y, cellOf(INK, 5));
          if (x % 5 === 0) for (let hang = Math.round(y) + 2; hang < deck; hang += 2) surface.set(x, hang, cellOf(INK, 2));
        }
      }
      // Below the water line nothing stands: the reflection is painted live.
      surface.z = 9;
      surface.rect(0, water, cols, rows - water, 0);
    },

    live(surface, time, mood) {
      surface.z = 1;
      if (dark) { twinkle(surface, 5, water * 0.6, time, 31); shootingStar(surface, water * 0.7, time, 8, 37); }
      else birds(surface, rows * 0.2, time, 2, 5);
      surface.z = 2;
      for (const index of [0, 1, 2]) {
        const width = 40 + index * 13, span = cols + 120;
        cloud(surface, -70 + ((index * 131 + 30 + time * (0.5 + index * 0.22)) % span), rows * (0.17 + index * 0.1), width, index + 12, dark ? 1.3 : 2.2);
      }
      const shipX = ((time * 0.8 + cols * 0.62) % (cols + 100)) - 50, shipY = rows * 0.36 + Math.sin(time * 0.2) * 1.5;
      surface.sprite(airship, shipX, shipY);
      if (Math.floor(time * 0.8) % 2) surface.rect(shipX + 1, shipY + 5, 2, 1, cellOf(ACCENT, 8));

      // Someone very large peeks over the towers, and ducks when nothing is going on.
      surface.z = 4;
      const giant = new Surface(24, 24), pose = mood.asking > 0.5 ? "cheer" : "stand", blink = Math.floor(time * 3) % 19 === 0;
      drawMascot(giant, mascot, pose, 0, 23, { blink });
      const rise = Math.round((1 - Math.max(mood.busy, mood.asking)) * 11 + Math.sin(time * 0.35) * 1.4);
      for (let y = 0; y < 48; y += 1) for (let x = 0; x < 48; x += 1) {
        const cell = giant.get(x >> 1, y >> 1);
        if (cell) surface.set(giantX + x, giantTop + rise + y, cellOf(INK, giantTones[toneOf(cell) - 1]));
      }
      if (!blink) {
        // Its eye wanders over the city.
        const [ex, ey, width] = mascotEye(mascot, pose), size = width * 2, pupil = width === 4 ? 4 : 3, look = Math.round(Math.sin(time * 0.23) * 1.2);
        const left = giantX + ex * 2, top = giantTop + rise + (23 - mascotSize(mascot, pose)[1] + ey) * 2;
        surface.rect(left, top, size, size, cellOf(INK, giantEye));
        surface.rect(left + ((size - pupil) >> 1) + look, top + ((size - pupil) >> 1), pupil, pupil, cellOf(INK, giantPupil));
      }

      // Windows follow their own hours; more of them stay lit while agents work.
      const share = (dark ? 0.24 : 0.05) + mood.busy * (dark ? 0.22 : 0.05);
      for (const pane of panes) {
        const slot = Math.floor(time / 11 + hash(pane.seed, 2) * 9);
        if (hash(pane.seed, slot, 3) < share) { surface.z = pane.tone === 7 ? 7 : 5; surface.rect(pane.x, pane.y, pane.w, pane.h, cellOf(hash(pane.seed, 7) < 0.2 ? GLOW : ACCENT, pane.tone)); }
      }
      surface.z = 8;
      for (const [x, y, seed] of beacons) if (Math.floor(time * 1.1 + seed * 0.37) % 3 === 0) { surface.set(x, y, cellOf(ACCENT, 8)); if (dark) for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) surface.light(x + dx, y + dy, cellOf(ACCENT, 2)); }
      if (signY) {
        // Neon: steady, with a flicker now and then.
        const flicker = hash(Math.floor(time * 7), 5) < 0.03 || !dark;
        surface.sprite(sign, signX, signY);
        if (flicker) for (let y = 0; y < 5; y += 1) for (let x = 0; x < 20; x += 1) if (surface.get(signX + x, signY + y) === cellOf(ACCENT, 8)) surface.set(signX + x, signY + y, cellOf(dark ? ACCENT : INK, dark ? 4 : 6));
      }

      // Cars on the bridge.
      if (cols >= 130) for (let index = 0; index < 7; index += 1) {
        const east = index % 2 === 0, x = (hash(index, 41) * cols + time * (3 + hash(index, 42) * 2.4) * (east ? 1 : -1) + cols * 400) % cols;
        surface.rect(x, deck - 1, 2, 1, cellOf(east ? ACCENT : INK, 8));
      }

      // The city on the water, broken into dashes that shimmer.
      surface.z = 9;
      const beat = Math.floor(time * 2);
      for (let y = water; y < rows; y += 1) {
        const depth = y - water, source = water - 1 - Math.round(depth * 1.55), wobble = Math.round(Math.sin(depth * 1.1 + beat * 0.45) * (0.5 + depth * 0.07));
        const gap = 0.42 + (depth / (rows - water)) * 0.3;
        for (let x = 0; x < cols; x += 1) {
          const cell = surface.get(x + wobble, source), tone = toneOf(cell);
          if (tone < 2 || noise1(x / 5 + depth * 3.7 + beat * 0.09, depth + 5) < gap - 0.18) continue;
          surface.set(x, y, cell - Math.min(tone - 1, depth > 12 ? 3 : 2));
        }
        if (depth % 4 === 1) for (let x = 0; x < cols; x += 1) if (noise1(x / 9 - beat * 0.05, depth + 60) > 0.74) surface.light(x, y, cellOf(INK, 2));
      }
    },
  };
}) satisfies SceneFactory;
