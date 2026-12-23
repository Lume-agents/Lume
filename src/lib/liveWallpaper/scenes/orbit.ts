import { blinking, drawMascot, mascotSize } from "../mascot";
import { questionMark, shootingStar, twinkle } from "../props";
import type { SceneFactory } from "../scene";
import { ACCENT, cellOf, clamp, dither, fbm, GLOW, hash, INK, noise1, noise2, ramp, sprite, type Surface } from "../surface";

/** A ringed giant and a very small planet with somebody on it. Every agent at work is one more satellite. */

const satellite = sprite(`
  555..6..555
  5_5.666.5_5
  55566866555
  5_5.666.5_5
  555..6..555`);
const rose = sprite(`
  .hh.
  hggh
  .hh.
  .4..
  .44.
  .4..`);

export default (function orbit({ cols, rows, dark, mascot, side = 0 }) {
  const wide = cols >= 120, radius = clamp(Math.min(rows * 0.27, cols * 0.18), 14, 48);
  const planet = { x: Math.round(cols * (wide ? 0.72 : 0.66)), y: Math.round(rows * 0.47) };
  const tilt = -0.34, cos = Math.cos(tilt), sin = Math.sin(tilt), flat = 0.27, inner = 1.32, outer = 2.02;
  const home = { x: Math.round(side + (cols - side) * 0.15), y: Math.round(rows * 0.86), radius: Math.round(clamp(rows * 0.15, 12, 24)) };
  const [mascotWidth, mascotHeight] = mascotSize(mascot, "stand");

  /** A point on the ring plane, `far` planet radii out; `front` tells which side of the planet it is on. */
  const onRing = (angle: number, far: number) => {
    const ex = Math.cos(angle) * far * radius, ey = Math.sin(angle) * far * radius * flat;
    return { x: planet.x + ex * cos - ey * sin, y: planet.y + ex * sin + ey * cos, front: ey > 0 };
  };
  const ringTone = (far: number, x: number, y: number) => {
    if (far < inner || far > outer || (far > 1.68 && far < 1.745)) return 0;
    const grooves = noise1(far * 34, 6);
    return dither(x, y, (far < 1.68 ? 2.6 + grooves * 3.2 : 1.4 + grooves * 2.6) * (1 - ramp(1.9, outer, far) * 0.6));
  };

  function ring(surface: Surface, front: boolean) {
    const reach = Math.ceil(outer * radius) + 1;
    for (let y = -reach; y <= reach; y += 1) for (let x = -reach; x <= reach; x += 1) {
      const ex = x * cos + y * sin, ey = (-x * sin + y * cos) / flat;
      if (ey > 0 !== front) continue;
      const far = Math.hypot(ex, ey) / radius, tone = ringTone(far, planet.x + x, planet.y + y);
      if (!tone) continue;
      // The planet's shadow falls across the far side of the ring.
      const shaded = !front && ex > 0.1 * radius && Math.abs(ey * flat + ex * 0.24) < radius * 0.42 && ex < radius * 1.9;
      surface.set(planet.x + x, planet.y + y, cellOf(far > 1.5 && far < 1.62 ? ACCENT : INK, shaded ? 1 : tone));
    }
  }

  return {
    still(surface) {
      // A band of dust and stars across the sky.
      surface.z = 1;
      for (let y = 0; y < rows; y += 1) for (let x = 0; x < cols; x += 1) {
        const band = 1 - Math.abs(y - rows * 0.42 + (x - cols * 0.4) * 0.32) / (rows * 0.36);
        const dust = band > 0 ? (fbm(x / 26, y / 17, 14, 4) - 0.46) * 5.2 * band : 0;
        if (dust > 0) surface.set(x, y, cellOf(fbm(x / 34, y / 34, 77, 2) > 0.52 ? GLOW : ACCENT, dither(x, y, Math.min(1.5, dust))));
        const pick = hash(x, y, 3);
        // By day it is a printed star chart: fewer stars, and none strong enough to look like dust on the screen.
        if (pick < (0.012 + Math.max(0, band) * 0.016) * (dark ? 1 : 0.6)) surface.set(x, y, cellOf(INK, 1 + Math.floor(hash(x, y, 4) ** 2.2 * (dark ? 6 : 3))));
      }
      if (wide) {
        // A constellation that looks like someone.
        const points = [[0, 9], [6, 6], [9, 0], [19, 0], [22, 4], [21, 9], [14, 11], [15, 18], [16, 25], [10, 19], [8, 25], [5, 16]].map(([x, y]) => [Math.round(cols * 0.36 + x * 1.5), Math.round(rows * 0.12 + y * 1.35)] as const);
        for (const [from, to] of [[0, 1], [1, 2], [2, 3], [3, 4], [4, 5], [5, 6], [6, 7], [7, 8], [7, 9], [9, 10], [9, 11], [11, 0]]) surface.line(points[from][0], points[from][1], points[to][0], points[to][1], (x, y) => ((x + y) % 2 ? -1 : cellOf(INK, 4)));
        for (const [x, y] of points) { surface.set(x, y, cellOf(INK, 6)); for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) surface.light(x + dx, y + dy, cellOf(INK, 2)); }
        surface.set(points[4][0] - 4, points[4][1], cellOf(ACCENT, 8));
      }

      surface.z = 4; ring(surface, false);
      surface.z = 8; ring(surface, true);

      // The small planet: craters, and a flag planted on top.
      surface.z = 9;
      surface.disc(home.x, home.y, home.radius + 1.5, 0);
      surface.disc(home.x, home.y, home.radius, (x, y) => {
        const nx = (x - home.x) / home.radius, ny = (y - home.y) / home.radius, light = clamp(0.5 - nx * 0.55 - ny * 0.75);
        return cellOf(INK, dither(x, y, dark ? 1.4 + light * 4.2 : 5.4 - light * 3.6));
      });
      for (const [dx, dy, r] of [[-0.42, -0.35, 0.16], [0.38, -0.12, 0.2], [-0.1, 0.12, 0.13], [0.1, -0.62, 0.09]]) {
        surface.ellipse(home.x + dx * home.radius, home.y + dy * home.radius, r * home.radius * 1.25, r * home.radius, 0);
        surface.ellipse(home.x + dx * home.radius + 0.6, home.y + dy * home.radius + 1, r * home.radius * 1.1, r * home.radius * 0.75, cellOf(INK, 2));
      }
      surface.sprite(rose, home.x - home.radius * 0.62, home.y - home.radius * 0.8 - 5);
    },

    live(surface, time, mood) {
      surface.z = 1;
      if (dark) { twinkle(surface, 9, rows, time, 17); shootingStar(surface, rows * 0.7, time, 12, 26); }

      // The giant turns: its bands drift, a storm goes by.
      const spin = Math.floor(time * 2) / 2;
      surface.z = 6;
      for (let y = Math.max(0, planet.y - Math.ceil(radius)); y <= Math.min(rows - 1, planet.y + radius); y += 1) {
        const half = Math.sqrt(Math.max(0, radius * radius - (y - planet.y) ** 2));
        for (let x = Math.max(0, Math.ceil(planet.x - half)); x <= Math.min(cols - 1, planet.x + half); x += 1) {
          const dx = (x - planet.x) / radius, dy = (y - planet.y) / radius, along = dx * cos + dy * sin, latitude = -dx * sin + dy * cos;
          const depth = Math.sqrt(Math.max(0, 1 - dx * dx - dy * dy)), longitude = Math.asin(clamp(along / Math.sqrt(Math.max(0.02, 1 - latitude * latitude)), -1, 1));
          const drift = longitude * 3 + spin * 0.035, wave = (noise2(drift * 2.2, latitude * 9, 8) - 0.5) * 0.11;
          const band = noise1((latitude + wave) * 7.5 + 20, 4), light = clamp(-dx * 0.55 - dy * 0.45 + depth * 0.72);
          // A thin lit edge keeps the night side round.
          const edge = depth < 0.2 ? 1.1 : 0, level = dark ? (2.2 + band * 4.4) * (0.2 + light * 0.95) + edge : (1.6 + band * 3.2) * (1.15 - light * 0.8) + edge;
          const storm = Math.hypot((((longitude - spin * 0.012 + 4) % 3.4) - 1.7) * 2.1, (latitude - 0.3) * 6.5);
          const colored = storm < 0.62 || band > 0.64;
          surface.set(x, y, storm > 0.62 && storm < 0.8 ? 0 : cellOf(colored ? ACCENT : INK, dither(x, y, storm < 0.62 ? 6 * light + 1 : level)));
        }
      }

      // Ice glinting along the ring.
      for (let index = 0; index < 34; index += 1) {
        const far = inner + hash(index, 21) * (outer - inner), spot = onRing(hash(index, 22) * 6.283 + time * (0.05 / far), far);
        surface.z = spot.front ? 8 : 4;
        if (toneOfRing(far)) surface.set(spot.x, spot.y, cellOf(index % 5 ? INK : ACCENT, dark ? 7 : 5));
      }
      // Two moons.
      for (const [far, size, speed, phase] of [[2.5, 3.4, 0.055, 0.6], [2.95, 2.1, 0.034, 3.4]]) {
        const spot = onRing(time * speed + phase, far);
        surface.z = spot.front ? 9 : 3;
        surface.disc(spot.x, spot.y, size, (x, y) => cellOf(INK, x - spot.x + (y - spot.y) < size * 0.35 ? 6 : 3));
      }
      // One satellite per agent at work.
      for (let index = 0; index < Math.min(5, mood.agents); index += 1) {
        const spot = onRing(time * (0.09 + index * 0.012) + index * 1.9 + 2.2, 1.16 + index * 0.13);
        surface.z = spot.front ? 10 : 3;
        surface.sprite(satellite, spot.x - 5, spot.y - 2);
        if (Math.floor(time * 1.5 + index) % 2) surface.set(spot.x, spot.y - 3, cellOf(ACCENT, 8));
      }

      // Somebody lives here.
      surface.z = 11;
      const feet = home.y - home.radius + 1, left = Math.round(home.x - mascotWidth / 2 + 1), flagX = home.x + Math.round(home.radius * 0.62), flagTop = Math.round(home.y - home.radius * 0.78 - 21);
      surface.rect(flagX, flagTop, 1, 22, cellOf(INK, 6));
      for (let step = 0; step < 13; step += 1) { const lift = Math.round(Math.sin(time * 1.4 - step * 0.5) * 0.9 * (step / 12)); surface.rect(flagX + 1 + step, flagTop + lift, 1, 8, cellOf(ACCENT, 7)); }
      for (const [x, y] of [[4, 1], [4, 2], [4, 3], [4, 4], [4, 5], [5, 1], [5, 2], [5, 3], [5, 4], [5, 5], [6, 5], [7, 5], [8, 5], [6, 4], [7, 4], [8, 4]]) surface.set(flagX + x, flagTop + 1 + y + Math.round(Math.sin(time * 1.4 - x * 0.5) * 0.9 * (x / 12)), 0);
      drawMascot(surface, mascot, mood.asking > 0.5 ? "cheer" : "stand", left - (mood.asking > 0.5 && mascot === "new" ? 4 : 0), feet, { blink: blinking(time, 4) || (mood.busy + mood.asking < 0.1 && Math.floor(time / 6) % 2 === 0) });
      questionMark(surface, left + mascotWidth + 2, feet - mascotHeight + 2, time, mood.asking);
    },
  };

  function toneOfRing(far: number) { return !(far > 1.66 && far < 1.76); }
}) satisfies SceneFactory;
