import { blinking, drawMini } from "../mascot";
import { birds, cloud, moonOrSun, stars, twinkle } from "../props";
import type { SceneFactory } from "../scene";
import { ACCENT, cellOf, clamp, dither, hash, INK, noise1, noise2, sprite } from "../surface";

/** A lighthouse turning over a quiet sea, and a small boat with somebody fishing. */

const boat = sprite(`
  5.....................5
  555...................5
  .5555555555555555555555
  .5_____________________
  ..55555555555555555555.
  ...5555555555555555555.
  ....55555555555555555..`);
const buoy = sprite(`
  ..5..
  .555.
  .5_5.
  55555
  .555.`);

export default (function coast({ cols, rows, dark, mascot, side = 0 }) {
  const horizon = Math.round(rows * 0.56), scale = clamp(rows / 150, 0.55, 1.2), wide = cols >= 120;
  const moon = { x: cols * 0.34, y: rows * 0.22, radius: clamp(rows * 0.075, 6, 12) };
  const cliffTop = Math.round(rows * 0.6), towerX = Math.round(cols * 0.85), tall = Math.round(54 * scale), lampY = cliffTop - tall - 4;
  const cliff = (y: number) => cols * 0.72 + (noise1(y / 5, 3) - 0.5) * 9 - Math.max(0, y - cliffTop) * 0.34 - (y - cliffTop > rows * 0.3 ? (y - cliffTop - rows * 0.3) * 0.8 : 0) + Math.max(0, 6 - (y - cliffTop)) * 1.6;

  return {
    still(surface) {
      surface.z = 1;
      if (dark) stars(surface, horizon, 0.013, 61);
      moonOrSun(surface, moon.x, moon.y, moon.radius, dark);
      // Land on the horizon.
      for (let x = 0; x < cols * 0.24; x += 1) for (let y = Math.round(horizon - 7 * (1 - x / (cols * 0.24)) * (0.5 + noise1(x / 9, 2))); y < horizon; y += 1) surface.set(x, y, cellOf(INK, 2));

      surface.z = 6;
      for (let y = cliffTop; y < rows; y += 1) {
        const edge = Math.round(cliff(y));
        for (let x = edge; x < cols; x += 1) {
          const inside = x - edge, down = y - cliffTop;
          // Layers of rock, cracked, brighter where the moon reaches the face.
          const layer = Math.floor((y + noise1(x / 14, 5) * 7) / 4), crack = hash(Math.floor((x + layer * 3) / (6 + (layer % 3))), layer, 8) < 0.16;
          const level = down < 2 ? 5 : crack ? 0 : clamp(4.4 - inside * 0.055 - down * 0.018 + (layer % 2) * 0.7, 1, 5);
          surface.set(x, y, cellOf(INK, level ? dither(x, y, level) : 0));
        }
      }
      for (let x = Math.round(cliff(cliffTop)) + 1; x < cols; x += 1) { const blade = hash(x, 77); if (blade < 0.5) surface.rect(x, cliffTop - Math.round(blade * 5), 1, Math.round(blade * 5), cellOf(INK, 5)); }

      // The tower: bands, gallery, lamp room and dome.
      surface.z = 7;
      for (let y = cliffTop - tall; y < cliffTop + 1; y += 1) {
        const t = (y - (cliffTop - tall)) / tall, half = 4 + t * 3.2, band = Math.floor(t * 5) % 2 === 0;
        for (let x = Math.round(towerX - half); x <= Math.round(towerX + half); x += 1) {
          const across = (x - towerX) / half;
          surface.set(x, y, cellOf(INK, clamp(Math.round((band ? 6 : 3) - Math.max(0, across) * 2), 1, 7)));
        }
      }
      surface.rect(towerX - 1, cliffTop - 7, 3, 7, 0);
      for (const t of [0.3, 0.55]) surface.rect(towerX, cliffTop - tall * (1 - t), 1, 3, 0);
      surface.rect(towerX - 6, cliffTop - tall - 1, 13, 2, cellOf(INK, 6));
      for (let x = towerX - 6; x <= towerX + 6; x += 2) surface.rect(x, cliffTop - tall - 4, 1, 3, cellOf(INK, 4));
      surface.rect(towerX - 6, cliffTop - tall - 5, 13, 1, cellOf(INK, 4));
      surface.rect(towerX - 3, cliffTop - tall - 9, 7, 8, 0);
      surface.rect(towerX - 4, cliffTop - tall - 9, 1, 8, cellOf(INK, 5)); surface.rect(towerX + 4, cliffTop - tall - 9, 1, 8, cellOf(INK, 5));
      surface.ellipse(towerX, cliffTop - tall - 9, 5, 4, (_, y) => (y < cliffTop - tall - 8 ? cellOf(INK, 6) : -1));
      surface.rect(towerX, cliffTop - tall - 16, 1, 4, cellOf(INK, 5));

      if (wide) {
        // The keeper's house.
        const x = towerX + 12, y = cliffTop + 1;
        surface.shape([[x - 2, y - 11], [x + 3, y - 18], [x + 17, y - 18], [x + 22, y - 11]], cellOf(INK, 5));
        surface.rect(x, y - 10, 20, 10, cellOf(INK, 3));
        surface.rect(x + 3, y - 7, 4, 4, cellOf(dark ? ACCENT : INK, dark ? 7 : 6)); surface.rect(x + 11, y - 7, 4, 7, 0);
        surface.rect(x + 13, y - 22, 3, 5, cellOf(INK, 5));
      }
    },

    live(surface, time, mood) {
      surface.z = 1;
      if (dark) twinkle(surface, 6, horizon * 0.8, time, 13);
      else { birds(surface, rows * 0.24, time, 4, 4, 34); }
      for (const index of [0, 1, 2]) cloud(surface, -70 + ((index * 117 + 20 + time * (0.4 + index * 0.16)) % (cols + 120)), horizon - 6 - index * 17, 52 - index * 9, index + 51, dark ? 1.25 : 2.1);

      // The sea: dashes that grow and drift toward the shore, and the moon's path across them.
      surface.z = 2;
      for (let y = horizon; y < rows; y += 1) {
        const near = (y - horizon) / (rows - horizon), stretch = 4 + near * 17, drift = time * (0.35 + near * 1.1);
        const swell = Math.sin(y * 0.9 - time * 0.55);
        for (let x = 0; x < cols; x += 1) {
          const wave = noise2(x / stretch + drift * 0.32, y * 0.55 - time * 0.09, 14);
          const crest = wave > 0.6 - near * 0.06 + swell * 0.03;
          let tone = y === horizon ? 3 : crest ? 1.6 + near * 2.2 : 0;
          const path = 1 - Math.abs(x - moon.x) / (moon.radius * (0.55 + near * 1.9));
          if (path > 0 && noise2(x / (2 + near * 5), y * 0.8 + time * 0.5, 23) > 0.6 - path * 0.3) tone = Math.max(tone, 3 + path * 3.2);
          surface.set(x, y, cellOf(!dark && path > 0 && tone > 3 ? ACCENT : INK, Math.round(tone)));
        }
      }
      // Foam along the rocks.
      surface.z = 6;
      for (let y = horizon + 8; y < rows; y += 1) {
        const edge = cliff(y), reach = 3 + Math.sin(time * 0.7 + y * 0.5) * 2.2;
        for (let step = 0; step < reach; step += 1) if (hash(Math.round(edge) - step, y, Math.floor(time * 1.4)) < 0.55) surface.set(edge - step, y, cellOf(INK, 6 - step));
      }

      // The beam turns once every eighteen seconds; both ends sweep the sea.
      const turn = (time * Math.PI * 2) / 18, power = dark ? 0.5 + mood.busy * 0.5 : 0;
      surface.z = 5;
      for (const side of [0, Math.PI]) {
        const facing = Math.cos(turn + side), depth = Math.sin(turn + side), reach = Math.abs(facing) * cols * 0.95;
        if (!power || reach < 12) continue;
        const direction = Math.sign(facing);
        for (let step = 4; step < reach; step += 1) {
          const half = 1 + step * (0.05 + Math.max(0, depth) * 0.05), fade = (1 - step / reach) ** 0.7 * power * (0.55 + 0.45 * Math.abs(facing));
          for (let across = -half; across <= half; across += 1) {
            const x = Math.round(towerX + direction * step), y = Math.round(lampY - 1 + across + step * 0.045 * (1 + Math.max(0, depth)));
            if (y < horizon + 26) surface.light(x, y, cellOf(ACCENT, dither(x, y, fade * (1.25 - Math.abs(across) / half) * 3.1)));
          }
        }
      }
      surface.z = 8;
      const flash = Math.max(0, Math.sin(turn)) ** 6;
      surface.rect(towerX - 2, lampY - 3, 5, 5, cellOf(dark ? ACCENT : INK, dark ? 8 : 2));
      if (dark && flash > 0.2) for (let ring = 3; ring < 5 + flash * 5; ring += 1) for (let a = 0; a < 16; a += 1) if ((a + ring) % 2) surface.set(towerX + Math.cos((a * Math.PI) / 8) * ring * 1.3, lampY - 1 + Math.sin((a * Math.PI) / 8) * ring, cellOf(ACCENT, Math.max(1, 7 - ring)));

      if (!wide) return;
      // The boat rocks; its line dips when there is something for you to answer.
      surface.z = 4;
      const bob = Math.round(Math.sin(time * 0.8) * 0.9), x = Math.round(side + (cols - side) * 0.13 + Math.sin(time * 0.05) * 8), y = Math.round(rows * 0.72) + bob;
      drawMini(surface, mascot, x + 7, y + 2, { blink: blinking(time, 5) });
      surface.sprite(boat, x, y);
      surface.line(x + 15, y, x + 28, y - 12, cellOf(INK, 6));
      const dip = mood.asking > 0.5 ? Math.floor(time * 3) % 2 : 0;
      surface.line(x + 28, y - 12, x + 31, y + 6 + dip * 2, cellOf(INK, 2));
      surface.rect(x + 31, y + 6 + dip * 2, 2, 1, cellOf(ACCENT, 8));
      const floatX = Math.round(cols * 0.5), floatY = Math.round(rows * 0.66 + Math.sin(time * 0.9 + 2) * 0.9);
      surface.sprite(buoy, floatX, floatY - 4);
      if (Math.floor(time * 0.7) % 3 === 0) surface.set(floatX + 2, floatY - 6, cellOf(ACCENT, 8));
    },
  };
}) satisfies SceneFactory;
