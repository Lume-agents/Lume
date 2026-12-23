import { blinking, drawMascot, drawSnore, mascotSize } from "../mascot";
import { birds, moonOrSun, questionMark, smoke, stars, twinkle } from "../props";
import type { SceneFactory } from "../scene";
import { ACCENT, cellOf, clamp, dither, GLOW, hash, INK, noise1, noise2, ramp, sprite, type Surface } from "../surface";

/** A clearing in the woods: a tent, a fire that burns brighter while agents work, and fireflies in the ferns. */

const flames = [
  sprite(`
    .......G.......
    ......GG.......
    ......GG...G...
    ...G..GGG......
    ......GGGG.....
    .....GGgGG..G..
    ....GGggGGG.G..
    ....GggggGGGG..
    ...GGggggggGG..
    ..GGgghhgggGG..
    ..GggghhhggGGG.
    .GGgghhhhhggGG.
    .GgghhhhhhhgGG.
    .GGghhhhhhhgG..
    ..GGghhhhhgGG..`),
  sprite(`
    ...............
    ........G......
    ....G..GG......
    .......GGG.....
    ......GGGG..G..
    ...G.GGgGG.GG..
    ...GGGggGGGGG..
    ...GGggggGGG...
    ..GGgghgggGG...
    ..GgghhhggGGG..
    .GGgghhhhggGG..
    .GgghhhhhhggGG.
    .GgghhhhhhhgGG.
    .GGgghhhhhggG..
    ..GGghhhhhgGG..`),
  sprite(`
    .....G.........
    ...............
    .....GG..G.....
    .....GG........
    ....GGGG.G.....
    ....GGgGGG.....
    ..G.GgggGGG....
    ..GGGgggggGG...
    ..GGggghggGG...
    ..GgghhhhggGG..
    .GGgghhhhhgGG..
    .GgghhhhhhggGG.
    .GgghhhhhhhgGG.
    .GGgghhhhhhgG..
    ..GGghhhhhgGG..`),
];
const logs = sprite(`
  ...5555555555555...
  .55___5555555___55.
  5555555555555555555
  .5555...555...5555.`);
const fern = sprite(`
  ....5....5...
  ..5.55..55.5.
  .55..55.5.55.
  5..55.555.5.5
  .55.5555.555.
  5..55555555..
  .5555555555.5
  ...5555555...`);
const mushroom = sprite(`
  ..eee..
  .ee_ee.
  eeeeeee
  ...5...
  ...5...`);

export default (function camp({ cols, rows, dark, mascot }) {
  const ground = rows - clamp(Math.round(rows * 0.17), 9, 26), scale = clamp(rows / 150, 0.6, 1.2), wide = cols >= 130;
  const [mascotWidth, tall] = mascotSize(mascot, "sit");
  const fireX = Math.min(Math.round(cols * (wide ? 0.7 : 0.6)), cols - mascotWidth - 18), tentX = Math.round(cols * (wide ? 0.27 : 0.2)), tentWidth = Math.round(52 * scale), tentTall = Math.round(34 * scale);
  const campers = fireX + 16;
  const flies = Array.from({ length: Math.round(cols / 13) }, (_, index) => ({ x: hash(index, 1, 90) * cols, y: ground - 4 - hash(index, 2, 90) * rows * 0.42, seed: index }));

  /** A trunk from the ground to past the top, its bark carved in long strokes. */
  function trunk(surface: Surface, center: number, width: number, tone: number, seed: number, light: number) {
    for (let y = 0; y < ground + 4; y += 1) {
      const flare = Math.max(0, (y - ground + 14) / 14) ** 2 * width * 0.45, bend = (noise1(y / 40, seed) - 0.5) * 7;
      const left = Math.round(center + bend - width / 2 - flare), right = Math.round(center + bend + width / 2 + flare);
      for (let x = left; x <= right; x += 1) {
        const across = (x - left) / Math.max(1, right - left), groove = noise2(x / 1.6, y / 15, seed + 4) > 0.71;
        const lit = light > 0 ? across : 1 - across;
        surface.set(x, y, groove ? 0 : cellOf(INK, dither(x, y, clamp(tone * (0.45 + lit * 0.95), 1, 7))));
      }
    }
  }
  /** Leaves closing the top corners. */
  function canopy(surface: Surface, time: number) {
    for (let index = 0; index < Math.round(cols * 0.62); index += 1) {
      const side = index % 2 ? 1 : -1, out = hash(index, 31) ** 1.7, x = side < 0 ? out * cols * 0.44 : cols - out * cols * 0.44;
      const y = hash(index, 32) * (rows * 0.24 * (1 - out) + 7), sway = Math.round(Math.sin(time * 0.6 + index * 0.9) * 0.62), tone = 2 + Math.floor(hash(index, 33) * 3);
      const size = 1 + Math.floor(hash(index, 34) * 2.4);
      for (let dy = -size; dy <= size; dy += 1) for (let dx = -size - 1; dx <= size + 1; dx += 1) if (Math.abs(dx) / (size + 1.4) + Math.abs(dy) / (size + 0.7) < 1) surface.set(x + dx + sway, y + dy, cellOf(INK, dy < 0 ? tone + 1 : tone));
    }
  }

  return {
    still(surface) {
      surface.z = 1;
      if (dark) stars(surface, ground - 20, 0.016, 81);
      moonOrSun(surface, cols * 0.5, rows * 0.2, clamp(rows * 0.06, 5, 10), dark);
      // Trees further and further away, each row fainter.
      for (const [row, tone, count] of [[0, 0.9, 15], [1, 1.7, 9]] as const) {
        surface.z = 2 + row;
        for (let index = 0; index < count; index += 1) {
          const x = ((index + 0.5 + (hash(index, row, 5) - 0.5) * 0.8) / count) * cols, width = 2 + row * 2 + hash(index, row, 6) * 2;
          if (Math.abs(x / cols - 0.5) < 0.09 + row * 0.05) continue;
          for (let y = 0; y < ground; y += 1) for (let step = 0; step < width; step += 1) { const cx = Math.round(x + step + (noise1(y / 30, index + row * 50) - 0.5) * 4); surface.set(cx, y, cellOf(INK, dither(cx, y, tone * (0.45 + 0.75 * ramp(0, ground, y))))); }
        }
        // Undergrowth at their feet.
        for (let x = 0; x < cols; x += 1) for (let y = Math.round(ground - 5 - row * 2 - noise1(x / 6, 60 + row) * 9); y < ground; y += 1) surface.set(x, y, cellOf(INK, dither(x, y, tone + 0.3)));
      }

      // Ground: a soft line, grass and a lit circle around the fire.
      surface.z = 5;
      surface.rect(0, ground, cols, rows - ground, 0);
      for (let x = 0; x < cols; x += 1) {
        const top = ground + Math.round((noise1(x / 18, 3) - 0.5) * 3);
        for (let y = top; y < rows; y += 1) surface.set(x, y, cellOf(INK, y === top ? 4 : dither(x, y, 2.1 - (y - top) / 13)));
        if (hash(x, 44) < 0.3) surface.rect(x, top - 1 - Math.floor(hash(x, 45) * 3), 1, 3, cellOf(INK, 4));
      }

      // The tent.
      surface.z = 6;
      const top = ground - tentTall, left = tentX - tentWidth / 2, right = tentX + tentWidth / 2, tip = tentX - tentWidth * 0.08;
      surface.shape([[tip, top], [right + 9, top + tentTall * 0.12], [right + 18, ground + 1], [right - 6, ground + 1]], cellOf(INK, 3));
      surface.shape([[tip, top], [right - 4, ground + 1], [left, ground + 1]], cellOf(INK, 5));
      for (const t of [0.24, 0.5, 0.76]) surface.line(tip + (right + 9 - tip) * t, top + tentTall * 0.12 * t, right - 5 + 23 * t, ground, 0);
      surface.shape([[tip + 1, top + 9], [tip + tentWidth * 0.19, ground + 1], [tip - tentWidth * 0.2, ground + 1]], dark ? (x, y) => cellOf(ACCENT, dither(x, y, 2.4 + ramp(top, ground, y) * 3.4)) : 0);
      surface.line(tip, top + 9, tip, ground, 0);
      surface.line(tip, top, tip - 3, top - 4, cellOf(INK, 5)); surface.line(tip, top, tip + 3, top - 4, cellOf(INK, 5));
      surface.line(left, ground, left - 10, ground + 3, cellOf(INK, 3)); surface.line(tip, top, left - 10, ground + 3, (x) => (x % 2 ? cellOf(INK, 2) : -1));

      surface.sprite(logs, fireX - 9, ground - 2);
      // A log to sit on.
      surface.rect(campers - 4, ground - 6, 25, 6, cellOf(INK, 4)); surface.rect(campers - 4, ground - 4, 25, 1, cellOf(INK, 2));
      surface.disc(campers + 21, ground - 3, 3, cellOf(INK, 6)); surface.disc(campers + 21, ground - 3, 1.2, 0);

      // Two old trees frame the clearing.
      surface.z = 8;
      trunk(surface, cols * 0.045, Math.round(17 * scale), 3.4, 5, 1);
      if (wide) trunk(surface, cols * 0.955, Math.round(20 * scale), 3.4, 9, -1);
      surface.z = 9;
      surface.sprite(fern, 2, ground - 5); surface.sprite(fern, Math.round(cols * 0.09), ground - 3, true);
      surface.sprite(fern, cols - 16, ground - 5, true); surface.sprite(fern, Math.round(cols * 0.86), ground - 3);
      surface.sprite(mushroom, Math.round(cols * 0.155), ground - 3); surface.sprite(mushroom, Math.round(cols * 0.84), ground - 4);
    },

    live(surface, time, mood) {
      surface.z = 1;
      if (dark) twinkle(surface, 5, ground * 0.6, time, 83); else birds(surface, rows * 0.24, time, 6, 3, 38);
      const working = mood.busy > 0.5, resting = !working && mood.asking < 0.5;

      surface.z = 7;
      if (dark) {
        // Firelight on whatever stands near it; it breathes with the flames.
        const reach = (30 + mood.busy * 14) * scale, breath = 0.9 + (noise1(time * 2.2, 5) - 0.5) * 0.3;
        for (let y = Math.max(0, Math.round(ground - reach)); y < rows; y += 1) for (let x = Math.round(fireX - reach * 1.5); x < fireX + reach * 1.5; x += 1) {
          const far = Math.hypot((x - fireX) / 1.45, y - ground + 6) / reach;
          if (far < 1) surface.tint(x, y, ACCENT, (1 - far) ** 1.2 * 0.72 * breath, 0.1);
        }
      } else smoke(surface, fireX, ground - 16, Math.round(40 * scale), time, 0.55 + mood.busy * 0.4, 21, 0.18);
      if (dark || mood.busy > 0.05) {
        const flame = flames[Math.floor(time * 5) % 3], low = Math.round((1 - mood.busy) * 6);
        surface.within(0, 0, cols, ground - 1, () => surface.sprite(flame, fireX - 7, ground - 16 + low, Math.floor(time * 2.5) % 2 === 1));
        for (let index = 0; index < (dark ? 7 : 3); index += 1) {
          const at = (time * (0.32 + hash(index, 8) * 0.2) + hash(index, 9)) % 1;
          if (at < 0.4 + mood.busy * 0.6) surface.set(fireX + Math.sin(at * 7 + index) * (2 + at * 7), ground - 14 - at * 36 * scale, cellOf(index % 2 ? ACCENT : GLOW, Math.round(7 - at * 5)));
        }
      }

      surface.z = 7;
      const seat = ground - 4;
      drawMascot(surface, mascot, "sit", campers, seat, { blink: resting || blinking(time, 2), flip: true });
      if (!resting) { surface.line(campers - 1, seat - 7, fireX + 7, ground - 12, cellOf(INK, 6)); surface.rect(fireX + 5, ground - 14, 3, 3, cellOf(INK, 8)); }
      if (resting) drawSnore(surface, campers - 9, seat - tall - 1, time);
      questionMark(surface, campers - 13, seat - tall + 3, time, mood.asking);

      surface.z = 10;
      canopy(surface, time);
      if (dark) for (const fly of flies) {
        // Fireflies wander and glow in their own time.
        const glow = Math.sin(time * (0.7 + hash(fly.seed, 3) * 0.6) + fly.seed * 2.1);
        if (glow < 0.1) continue;
        const x = fly.x + Math.sin(time * 0.17 + fly.seed) * 9 + Math.sin(time * 0.41 + fly.seed * 3) * 3, y = fly.y + Math.sin(time * 0.23 + fly.seed * 1.7) * 6;
        surface.set(x, y, cellOf(ACCENT, Math.round(3 + glow * 5)));
        if (glow > 0.6) for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) surface.light(x + dx, y + dy, cellOf(ACCENT, 2));
      }
    },
  };
}) satisfies SceneFactory;
