import { blinking, drawMascot, drawSnore, mascotSize } from "../mascot";
import { birds, blade, clockDigits, cloud, moonOrSun, questionMark, stringLights } from "../props";
import type { SceneFactory } from "../scene";
import { ACCENT, cellOf, clamp, dither, hash, INK, noise1, sprite, type Surface } from "../surface";

/** A cozy room: rain on the window at night, sun by day, a cat on the sill and the mascot at the desk. */

const lampHead = sprite(`
  ....55....
  ...5555...
  ..555555..
  .55555555.
  5555555555`);
const mug = sprite(`
  66666..
  666666.
  66666.6
  666666.
  66666..`);
const radio = sprite(`
  .........4....4...
  ..........4..4....
  .5555555555555555.
  .5_____5555_____5.
  .5_555_5__5_555_5.
  .5_5_5_5555_5_5_5.
  .5_555_5__5_555_5.
  .5_____5555_____5.
  .5555555555555555.`);
const globe = sprite(`
  ...5555...
  .55_5555_.
  .5__555555
  55_5555__5
  5555__55_5
  555___5555
  .555_5555.
  .5555_555.
  ...5555...
  ....44....
  ...4444...`);
const trophy = sprite(`
  5555555
  _55555_
  5_555_5
  .55555.
  ..555..
  ...5...
  ..555..`);
const leaf = sprite(`
  ..5..
  .555.
  55_55
  .5_5.
  ..5..`);
const smallLeaf = sprite(`
  .5.
  555
  .5.`);
const cat = sprite(`
  .6.....6...
  .66...66...
  .6666666...
  .6666666...
  .6666666...
  ..66666....
  ..666666...
  .66666666..
  .666666666.
  .666666666.
  66666666666
  66666666666
  .666666666.`);
const catEars = sprite(`
  .6.........
  .66...66...`);
const note = sprite(`
  ..gg
  ..g.
  ..g.
  ggg.
  ggg.`);
export default (function studio({ cols, rows, dark, mascot }) {
  const floor = rows - clamp(Math.round(rows * 0.15), 9, 24);
  const wide = cols >= 150, roomy = cols >= 118;
  const windowWidth = clamp(Math.round(cols * 0.42), 40, 108);
  const windowLeft = Math.round(cols * 0.5 - windowWidth * (wide ? 0.55 : 0.62));
  const windowRight = windowLeft + windowWidth;
  const sill = floor - clamp(Math.round(rows * 0.3), 22, 46);
  const bar = Math.round(sill * 0.4);
  const mullions = [windowLeft + Math.round(windowWidth * 0.34), windowLeft + Math.round(windowWidth * 0.7)];

  const deskWidth = 58, deskTop = floor - 27;
  // In a narrow pane the desk runs off the side, so whoever works at it still fits.
  const deskLeft = Math.max(26, cols - (wide ? 29 : 6) - deskWidth);
  const seat = deskLeft - 9, seatTop = floor - 19;
  const lampX = deskLeft + deskWidth - 7, screenX = deskLeft + 23;
  const [mascotWidth, mascotHeight] = mascotSize(mascot, "sit");
  const mascotLeft = Math.round(seat - mascotWidth / 2 + 4);
  const shelfLeft = Math.max(windowRight + 12, deskLeft + 6), shelfRight = Math.min(cols - 7, shelfLeft + 56), shelfY = Math.round(deskTop * 0.46);
  const cabinetLeft = windowLeft + 4, cabinetRight = Math.min(windowLeft + 62, seat - 26), cabinetTop = floor - 19;
  const drops = Array.from({ length: Math.round(windowWidth / 2.5) }, (_, index) => ({
    x: windowLeft + 3 + hash(index, 1) * (windowWidth + 6), speed: 24 + hash(index, 2) * 14, phase: hash(index, 3) * 200, length: 3 + Math.floor(hash(index, 4) * 4),
  }));
  const vines = Array.from({ length: 6 }, (_, index) => ({ from: index * 2.4 - 6, length: 9 + Math.round(hash(index, 61) * 20), lean: (index - 2.5) * 0.17, seed: index * 9 }));

  function books(surface: Surface, left: number, right: number, shelf: number, seed: number) {
    let x = left;
    for (let index = 0; x < right - 2; index += 1) {
      const thick = 2 + Math.floor(hash(index, seed) * 3), tall = 9 + Math.floor(hash(index, seed, 2) * 6);
      if (hash(index, seed, 5) < 0.12) { x += 4; continue; }
      if (x + thick > right) break;
      const accent = hash(index, seed, 3) < 0.15, tone = accent ? 5 : 3 + Math.floor(hash(index, seed, 4) * 3);
      surface.rect(x, shelf - tall, thick, tall, cellOf(accent ? ACCENT : INK, tone));
      surface.rect(x, shelf - tall + 2, thick, 1, 0);
      if (thick > 2) surface.rect(x, shelf - 3, thick, 1, 0);
      x += thick + 1;
    }
  }

  return {
    still(surface) {
      // Outside: hills far away, fading as they fall into the haze.
      surface.z = 1;
      moonOrSun(surface, windowLeft + windowWidth * 0.53, bar + (sill - bar) * 0.3, Math.min(9, windowWidth * 0.1), dark);
      for (let x = windowLeft; x < windowRight; x += 1) {
        const far = sill - 12 - noise1(x / 26, 4) * 22, near = sill - 3 - noise1(x / 15, 9) * 13;
        for (let y = Math.round(far); y < sill; y += 1) surface.set(x, y, cellOf(INK, dither(x, y, 2 - (y - far) / 22)));
        for (let y = Math.round(near); y < sill; y += 1) surface.set(x, y, y - near < 1 ? cellOf(INK, 2) : 0);
      }

      // The wall hides what the sky painted around the window.
      surface.z = 3;
      surface.rect(0, 0, windowLeft - 3, sill, 0);
      surface.rect(windowRight + 3, 0, cols, sill, 0);
      surface.rect(0, sill, cols, rows, 0);

      surface.z = 4;
      surface.rect(windowLeft - 3, 0, 3, sill, cellOf(INK, 2));
      surface.rect(windowRight, 0, 3, sill, cellOf(INK, 2));
      for (const x of mullions) surface.rect(x, 0, 2, sill, cellOf(INK, 2));
      surface.rect(windowLeft, bar, windowWidth, 3, cellOf(INK, 2));
      surface.rect(windowLeft - 7, sill, windowWidth + 14, 3, cellOf(INK, 3));

      // Floor boards and skirting.
      surface.rect(0, floor, cols, 1, cellOf(INK, 2));
      for (let y = floor + 3; y < rows; y += 1) {
        const plank = Math.floor((y - floor) / 5), seam = Math.floor(hash(plank, 3) * 60);
        for (let x = 0; x < cols; x += 1) if ((y - floor) % 5 !== 4 && (x + seam) % 46) surface.set(x, y, cellOf(INK, 1));
      }

      if (wide) {
        const left = 7, right = Math.min(47, windowLeft - 12), top = floor - 84;
        surface.z = 5;
        if (right - left > 22) {
          surface.frame(left, top, right - left, floor - top, cellOf(INK, 4), 2);
          for (const y of [top + 22, top + 43, top + 64]) surface.rect(left + 2, y, right - left - 4, 2, cellOf(INK, 4));
          books(surface, left + 4, right - 15, top + 22, 11);
          surface.sprite(globe, right - 14, top + 11);
          surface.sprite(radio, left + 4, top + 34);
          books(surface, left + 24, right - 4, top + 43, 23);
          books(surface, left + 4, right - 4, top + 64, 37);
          surface.sprite(trophy, left + 5, floor - 9);
          books(surface, left + 14, right - 4, floor - 2, 41);
          surface.rect(left + 7, top - 7, 11, 7, cellOf(INK, 5));
          surface.rect(left + 7, top - 5, 11, 1, 0);
          for (let index = 0; index < 13; index += 1) surface.sprite(leaf, left + 1 + hash(index, 71) * 18, top - 18 + hash(index, 72) * 9);
        }
      }

      if (cabinetRight - cabinetLeft > 34) {
        // A low cabinet with a record player.
        surface.z = 5;
        surface.rect(cabinetLeft, cabinetTop, cabinetRight - cabinetLeft, 2, cellOf(INK, 5));
        surface.rect(cabinetLeft + 1, cabinetTop + 3, cabinetRight - cabinetLeft - 2, 12, cellOf(INK, 3));
        const middle = Math.round((cabinetLeft + cabinetRight) / 2);
        surface.rect(middle, cabinetTop + 3, 1, 12, 0);
        for (const x of [middle - 5, middle + 3]) surface.rect(x, cabinetTop + 8, 3, 1, 0);
        for (const x of [cabinetLeft + 3, cabinetRight - 5]) surface.rect(x, cabinetTop + 15, 2, 4, cellOf(INK, 3));
        surface.rect(cabinetLeft + 5, cabinetTop - 5, 29, 5, cellOf(INK, 5));
        surface.rect(cabinetLeft + 7, cabinetTop - 3, 3, 1, 0);
        books(surface, cabinetLeft + 39, cabinetRight - 2, cabinetTop, 83);
      }

      // Desk, laptop seen from the side, mug and lamp.
      surface.z = 6;
      surface.rect(deskLeft, deskTop, deskWidth, 4, cellOf(INK, 5));
      surface.rect(deskLeft + 5, deskTop + 4, 3, floor - deskTop - 4, cellOf(INK, 4));
      surface.rect(deskLeft + deskWidth - 22, deskTop + 5, 18, floor - deskTop - 7, cellOf(INK, 4));
      for (const y of [deskTop + 11, deskTop + 18]) surface.rect(deskLeft + deskWidth - 22, y, 18, 1, 0);
      for (const y of [deskTop + 8, deskTop + 15, deskTop + 21]) surface.rect(deskLeft + deskWidth - 15, y, 4, 1, 0);
      surface.rect(screenX - 15, deskTop - 1, 15, 1, cellOf(INK, 7));
      surface.line(screenX - 1, deskTop - 2, screenX + 4, deskTop - 14, cellOf(INK, 7), 2);
      surface.sprite(mug, screenX + 8, deskTop - 5);
      surface.rect(lampX - 4, deskTop - 1, 9, 1, cellOf(INK, 5));
      surface.line(lampX, deskTop - 2, lampX + 3, deskTop - 15, cellOf(INK, 5));
      surface.line(lampX + 3, deskTop - 15, lampX - 5, deskTop - 26, cellOf(INK, 5));
      surface.sprite(lampHead, lampX - 13, deskTop - 28);

      // Chair.
      surface.rect(seat - 8, seatTop, 24, 3, cellOf(INK, 4));
      surface.line(seat - 8, seatTop - 2, seat - 13, seatTop - 23, cellOf(INK, 4), 3);
      surface.rect(seat + 2, seatTop + 3, 3, floor - seatTop - 8, cellOf(INK, 4));
      surface.line(seat - 7, floor - 3, seat + 3, floor - 6, cellOf(INK, 4));
      surface.line(seat + 13, floor - 3, seat + 3, floor - 6, cellOf(INK, 4));
      surface.rect(seat - 8, floor - 2, 2, 2, cellOf(INK, 5));
      surface.rect(seat + 13, floor - 2, 2, 2, cellOf(INK, 5));

      if (roomy && shelfRight - shelfLeft > 24) {
        surface.rect(shelfLeft, shelfY, shelfRight - shelfLeft, 2, cellOf(INK, 4));
        books(surface, shelfLeft + 3, shelfLeft + (shelfRight - shelfLeft) * 0.42, shelfY, 53);
        surface.frame(shelfRight - 24, shelfY - 10, 21, 10, cellOf(INK, 5));
      }
      if (wide) {
        // Floor plant in the corner.
        const x = cols - 15;
        surface.shape([[x - 9, floor - 16], [x + 9, floor - 16], [x + 7, floor], [x - 7, floor]], cellOf(INK, 5));
        surface.rect(x - 10, floor - 18, 21, 3, cellOf(INK, 5));
        surface.rect(x - 9, floor - 14, 19, 1, 0);
        for (const [dx, dy, width, bend, tone] of [[-3, -62, 9, 0.05, 3], [7, -58, 9, -0.1, 4], [-16, -50, 9, 0.16, 4], [14, -44, 8, -0.2, 3], [-19, -33, 8, 0.24, 5], [16, -30, 8, -0.26, 5], [-6, -42, 9, 0.12, 5]] as const) {
          blade(surface, x, floor - 18, x + dx, floor + dy, width, bend, cellOf(INK, tone));
        }
      }

      if (dark) {
        // The lamp: a cone of light on the desk.
        surface.z = 9;
        const mouth = deskTop - 23;
        for (let y = mouth; y < deskTop + 4; y += 1) {
          const half = 4 + (y - mouth) * 0.62;
          for (let x = lampX - 8 - half; x <= lampX - 8 + half; x += 1) {
            const edge = 1 - Math.abs(x - (lampX - 8)) / half;
            surface.tint(x, y, ACCENT, y < deskTop ? 0.16 + edge * 0.3 : 0.35 + edge * 0.5, 0.42);
          }
        }
      } else {
        // Sun through the window, lying on the floor boards.
        surface.z = 4;
        for (let y = floor + 3; y < rows; y += 1) for (let x = windowLeft + (y - floor) * 1.6; x < windowRight + (y - floor) * 1.6; x += 1) if ((x - windowLeft - (y - floor) * 1.6) % 37 > 3) surface.tint(x, y, ACCENT, 0.9);
      }
    },

    live(surface, time, mood) {
      surface.within(windowLeft, 0, windowWidth, sill, () => {
        surface.z = 2;
        if (dark) {
          for (const drop of drops) {
            const y = ((drop.phase + time * drop.speed) % (sill + 50)) - 20;
            for (let step = 0; step < drop.length; step += 1) surface.set(drop.x - (y + step) * 0.24, y + step, cellOf(INK, step > drop.length / 2 ? 6 : 4));
          }
        } else {
          for (const index of [0, 1, 2]) {
            const width = 26 + index * 7, span = windowWidth + 60;
            cloud(surface, windowLeft - 45 + ((index * 53 + time * (0.7 + index * 0.25)) % span), bar * 0.75 + index * 19, width, index + 3, 3);
          }
          birds(surface, bar + 12, time, 5, 3);
        }
      });

      // The hanging plant sways; its pot does not.
      surface.z = 7;
      const potX = windowRight - 8, potY = Math.min(30, bar - 6);
      for (const side of [-5, 5]) surface.line(potX + side, potY, potX + side * 0.3, 0, cellOf(INK, 3));
      for (const vine of vines) {
        for (let step = 0; step < vine.length; step += 1) {
          const sway = Math.sin(time * 0.55 + vine.seed) * (step / vine.length) * 1.6;
          const x = potX + vine.from + vine.lean * step + Math.sin(step * 0.45 + vine.seed) * 1.2 + sway, y = potY + 6 + step;
          surface.set(x, y, cellOf(INK, 3));
          if (step % 3 === 1) surface.sprite(smallLeaf, x + (step % 2 ? 0 : -2), y - 1);
        }
      }
      surface.shape([[potX - 8, potY], [potX + 8, potY], [potX + 5, potY + 7], [potX - 5, potY + 7]], cellOf(INK, 5));
      surface.rect(potX - 8, potY + 2, 17, 1, 0);

      if (roomy) {
        // The cat watches the weather, tail hanging from the sill.
        const catX = windowLeft + 9, breath = Math.floor(time / 1.7) % 2;
        const swing = Math.sin(time * 0.9) * 2.4 + Math.sin(time * 0.37) * 1.4;
        for (let step = 0; step < 13; step += 1) surface.rect(catX + 9 + swing * (step / 12) ** 1.6 + (step > 9 ? step - 9 : 0) * 0.7, sill - 1 + step, 2, 1, cellOf(INK, 6));
        surface.sprite(cat, catX, sill - 13);
        if (breath && hash(Math.floor(time / 1.7), 8) < 0.3) { surface.rect(catX, sill - 13, 11, 1, 0); surface.sprite(catEars, catX, sill - 13); }
      }

      if (cabinetRight - cabinetLeft > 34) {
        // The record turns: one glint goes round.
        const x = cabinetLeft + 18, y = cabinetTop - 7;
        surface.ellipse(x, y, 12, 1.6, cellOf(INK, 6));
        surface.set(x + Math.cos(time * 1.5) * 8, y + Math.sin(time * 1.5) * 0.9, 0);
        surface.set(x + Math.cos(time * 1.5 + 0.4) * 8, y + Math.sin(time * 1.5 + 0.4) * 0.9, 0);
        surface.line(x + 14, y - 3, x + 6, y - 1, cellOf(INK, 7));
        for (const index of [0, 1]) {
          const at = (time / 7 + index * 0.5) % 1;
          if (at < 0.55) surface.sprite(note, x + 3 + index * 9 + Math.sin(at * 14) * 2, y - 6 - at * 26);
        }
      }

      if (roomy && shelfRight - shelfLeft > 24) clockDigits(surface, shelfRight - 22, shelfY - 8, mood.minutes, time, cellOf(ACCENT, 7));

      // The mug steams.
      for (let rise = 0; rise < 9; rise += 1) if (hash(rise, Math.floor(time * 3)) < 0.62 - rise * 0.05) surface.light(screenX + 10 + Math.sin(time * 1.3 - rise * 0.8) * 1.4, deskTop - 7 - rise, cellOf(INK, 4 - Math.floor(rise / 3)));

      surface.z = 8;
      const working = mood.busy > 0.5, resting = !working && mood.asking < 0.5;
      const typing = working ? [0, 1, 0, 0, 1, 0, 1, 1][Math.floor(time * 5) % 8] : 0;
      if (dark && working) {
        // The screen lights the air in front of it.
        for (let step = 0; step < 14; step += 1) for (let y = -12; y < 0; y += 1) surface.tint(screenX + 1 - y * 0.36 - step, deskTop + y, ACCENT, (0.42 - step * 0.026) * (1 - Math.abs(y + 6) / 9), 0.42);
      }
      drawMascot(surface, mascot, "sit", mascotLeft, seatTop + 3, { blink: resting || blinking(time), typing });
      if (resting) drawSnore(surface, mascotLeft + mascotWidth - 4, seatTop - mascotHeight - 1, time);
      questionMark(surface, mascotLeft + mascotWidth - 3, seatTop - mascotHeight + 4, time, mood.asking);

      surface.z = 9;
      const hooks: Array<[number, number]> = wide ? [[0, 8], [windowLeft - 6, 4], [mullions[0] + 1, 6], [mullions[1] + 1, 6], [windowRight + 6, 4], [cols - 1, 8]] : [[0, 6], [Math.round(cols / 2), 5], [cols - 1, 6]];
      stringLights(surface, hooks, 5, time, dark);
    },
  };
}) satisfies SceneFactory;
