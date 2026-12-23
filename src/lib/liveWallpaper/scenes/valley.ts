import { blinking, drawMascot, drawSnore, mascotSize } from "../mascot";
import { cloud, frond, moonOrSun, questionMark, shootingStar, stars, twinkle } from "../props";
import type { SceneFactory } from "../scene";
import { ACCENT, cellOf, clamp, dither, GLOW, hash, INK, noise1, noise2, ramp, sprite, type Surface } from "../surface";

/** The mascot's relatives at home: a smoking volcano, long necks crossing the plain, wings over the ferns. */

const wings = [sprite(`
  ....4..............
  .....44............
  ......444..........
  .......4444........
  ........44444..44..
  ..........4444444_4
  ........44444......
  .......4444........
  .....444...........`), sprite(`
  ...................
  ...................
  ...................
  .....444444........
  ..4444444444...44..
  44......44444444_44
  .....444444........
  ...................
  ...................`)];

export default (function valley({ cols, rows, dark, mascot }) {
  const plain = Math.round(rows * 0.68), shore = plain + Math.round(rows * 0.045), scale = clamp(rows / 150, 0.55, 1.2), wide = cols >= 130;
  const crater = { x: Math.round(cols * 0.4), y: Math.round(rows * 0.24), half: 8 * scale };
  const ground = (x: number) => rows * 0.88 - Math.max(0, Math.abs(x / cols - 0.5) * 2 - 0.36) ** 1.4 * 34 * scale - (noise1(x / 19, 6) - 0.5) * 4;
  const cone = (x: number) => {
    const away = Math.max(0, Math.abs(x - crater.x) - crater.half) / (cols * 0.3);
    return crater.y + (plain - crater.y) * Math.min(1, away) ** 0.62 + (noise1(x / 5, 9) - 0.5) * 4 * scale * Math.min(1, away * 5);
  };
  const [mascotWidth, mascotTall] = mascotSize(mascot, "stand");
  const rock = Math.min(Math.round(cols * (wide ? 0.8 : 0.7)), cols - mascotWidth - 7);

  /**
   * A long neck seen from the side, walking to the right (`way` 1) or to the left; `drink` lowers its head.
   * It is drawn twice: first a dark edge, so it stands out from the mountain behind, then the animal.
   */
  function sauropod(surface: Surface, x: number, feet: number, size: number, stride: number, way: number, tone: number, drink: number) {
    const at = (dx: number, dy: number) => [x + dx * size * way, feet - dy * size] as const;
    const reach = 26 + drink * 9, rise = 42 - drink * 38, bendX = 13 + drink * 13, bendY = 27 + drink * 4;
    for (const grow of [1.1, 0]) {
      const body = grow ? 0 : cellOf(INK, tone), far = grow ? 0 : cellOf(INK, tone - 1);
      const limb = (from: number, swing: number, fill: number) => {
        for (let step = 0; step <= 12 * size; step += 1) {
          const t = step / (12 * size), [lx, ly] = at(from + swing * 2.6 * t, 11 - t * 11), width = Math.max(2, Math.round((3.4 - t * 0.9) * size)) + Math.round(grow * 2);
          surface.rect(lx - width / 2, ly, width, 1, fill);
        }
      };
      limb(-7, Math.sin(stride + 2), far); limb(5.5, Math.sin(stride + 5), far);
      // Tail, body and neck taper into each other.
      for (let step = 0; step <= 40; step += 1) { const t = step / 40, [tx, ty] = at(-9 - t * 24, 14.5 - t * 8 + Math.sin(t * 3.4 + stride * 0.3) * 1.6 + t * t * 5); surface.disc(tx, ty, Math.max(0.6, 4.4 * (1 - t) ** 1.3 * size) + grow, body); }
      for (let step = 0; step <= 20; step += 1) { const t = step / 20, [bx, by] = at(-9 + t * 18, 14.5 + Math.sin(t * Math.PI) * 1.6); surface.disc(bx, by, (4.6 + Math.sin(t * Math.PI) * 1.9) * size + grow, body); }
      for (let step = 0; step <= 44; step += 1) {
        const t = step / 44, [nx, ny] = at((1 - t) ** 2 * 8 + 2 * t * (1 - t) * bendX + t * t * reach, (1 - t) ** 2 * 16 + 2 * t * (1 - t) * bendY + t * t * rise);
        surface.disc(nx, ny, Math.max(0.9, (4.6 * (1 - t) ** 1.7 + 1.35) * size) + grow, body);
      }
      const [hx, hy] = at(reach + 1.6, rise - drink * 0.6);
      surface.ellipse(hx, hy, 3.4 * size + grow, 1.9 * size + grow, body);
      if (grow) continue;
      if (size > 0.8) surface.set(hx + way * size * 0.4, hy - size * 0.7, 0);
      // Light along the back.
      for (let step = 0; step <= 20; step += 1) { const t = step / 20, [bx, by] = at(-9 + t * 18, 14.5 + Math.sin(t * Math.PI) * 1.6 + 4.2 + Math.sin(t * Math.PI) * 1.8); surface.set(bx, by, cellOf(INK, tone + 2)); }
      limb(-5, Math.sin(stride), body); limb(7.5, Math.sin(stride + 3.2), body);
    }
  }

  /** A tree fern: a ringed trunk under a crown of feathered leaves. */
  function palm(surface: Surface, x: number, foot: number, tall: number, lean: number, tone: number, seed: number, sway: number) {
    const top = [x + lean * tall, foot - tall] as const, steps = Math.round(tall);
    const leaves = [-2.95, -2.5, -2.05, -1.57, -1.08, -0.62, -0.18].map((angle, index) => ({ angle: angle + (hash(index, seed) - 0.5) * 0.24, long: tall * (0.4 + hash(index, seed, 2) * 0.12) }));
    for (const index of [3, 2, 4]) frond(surface, top[0], top[1], leaves[index].angle + sway * 0.012, leaves[index].long * 0.8, 0.34, Math.max(1, tone - 1), 0.2, 3);
    for (let step = 0; step <= steps; step += 1) { const t = step / steps, cx = x + lean * tall * t ** 1.6, width = 3.4 - t * 1.4; surface.rect(cx - width / 2, foot - tall * t, Math.max(2, Math.round(width)), 1, step % 4 === 3 ? 0 : cellOf(INK, tone)); }
    for (const index of [1, 5, 0, 6]) frond(surface, top[0], top[1], leaves[index].angle + sway * 0.02, leaves[index].long, 0.52, tone, 0.21, 3);
    surface.disc(top[0], top[1], 1.6, cellOf(INK, tone + 1));
  }
  function fernBush(surface: Surface, x: number, foot: number, size: number, tone: number, seed: number, sway: number) {
    for (const [angle, reach] of [[-1.95, 0.9], [-1.2, 0.95], [-1.57, 1], [-2.45, 0.95], [-0.7, 0.9], [-2.9, 0.8], [-0.25, 0.8]]) {
      frond(surface, x, foot, angle + (hash(Math.round(angle * 9), seed) - 0.5) * 0.2 + sway * 0.02, size * reach, 0.42, Math.abs(angle + 1.57) < 0.6 ? tone - 1 : tone, 0.2);
    }
  }

  return {
    still(surface) {
      surface.z = 1;
      if (dark) stars(surface, plain, 0.013, 101);
      moonOrSun(surface, cols * 0.76, rows * 0.23, clamp(rows * 0.08, 7, 13), dark);

      surface.z = 3;
      for (let x = 0; x < cols; x += 1) {
        const far = Math.round(plain - 7 - noise1(x / 24, 17) * 15 * scale);
        for (let y = far; y < plain + 2; y += 1) surface.set(x, y, cellOf(INK, dither(x, y, 1.6 * (1 - (y - far) / 30))));
      }
      // The volcano: gullies run down its sides, one flank in the light.
      surface.z = 4;
      for (let x = Math.round(crater.x - cols * 0.3); x < crater.x + cols * 0.3; x += 1) {
        const top = Math.round(cone(x) + (Math.abs(x - crater.x) < crater.half ? 2 + Math.sin(x * 1.3) : 0));
        for (let y = top; y < plain + 2; y += 1) {
          const down = (y - crater.y) / (plain - crater.y), side = (x - crater.x) / (crater.half + down * cols * 0.3), gully = noise2(side * 9 + 20, down * 2.2, 25);
          const level = gully > 0.6 ? 0.6 : (side > 0 ? 3.1 : 1.7) * (1 - down * 0.62) + (y === top ? 1.6 : 0);
          surface.set(x, y, cellOf(INK, dither(x, y, level)));
        }
      }

      // A strip of plain, then the lake.
      surface.z = 5;
      for (let x = 0; x < cols; x += 1) {
        const edge = shore + Math.round((noise1(x / 13, 23) - 0.5) * 3);
        for (let y = plain; y < rows; y += 1) surface.set(x, y, cellOf(INK, y === plain ? 3 : y < edge ? dither(x, y, 1.3) : y === edge ? 3 : hash(x >> 2, y, 21) < 0.028 ? 2 : 0));
      }

      surface.z = 9;
      for (let x = 0; x < cols; x += 1) { const top = Math.round(ground(x)); for (let y = top; y < rows; y += 1) surface.set(x, y, cellOf(INK, y === top ? 5 : dither(x, y, 3 * (1 - (y - top) / (13 * scale))))); }
      // A rock to look from.
      const base = ground(rock + 8) + 3;
      surface.shape([[rock - 6, base], [rock - 3, base - 9 * scale], [rock + 5, base - 13 * scale], [rock + 21, base - 13 * scale], [rock + 27, base - 6 * scale], [rock + 31, base]], (x, y) => { const layer = Math.floor((y + noise1(x / 6, 8) * 3) / 3); return cellOf(INK, y < base - 12 * scale ? 6 : hash(Math.floor((x + layer * 5) / 7), layer, 3) < 0.2 ? 0 : 3 + (layer % 2)); });
    },

    live(surface, time, mood) {
      surface.z = 1;
      if (dark) { twinkle(surface, 5, plain * 0.7, time, 103); shootingStar(surface, plain * 0.7, time, 105, 33); }
      surface.z = 2;
      cloud(surface, -60 + ((time * 0.5 + 170) % (cols + 100)), rows * 0.4, 44, 105, dark ? 1.2 : 2);

      // Its smoke leans with the wind; the crater glows, brighter while agents work.
      const heat = 0.5 + mood.busy * 0.5;
      surface.z = 3;
      for (let rise = 0; rise < crater.y + 6; rise += 1) {
        const up = rise / (crater.y + 6), wide = crater.half * (0.55 + up * 2.6), center = crater.x + rise * 0.62 + Math.sin(rise * 0.13 - time * 0.3) * (1 + up * 5);
        for (let across = -wide; across <= wide; across += 1) {
          const x = Math.round(center + across), y = Math.round(crater.y + 2 - rise), puff = noise2(across / 6 + 9, rise / 7 - time * 0.42, 51), level = (puff - 0.3 + (1 - up) * 0.16) * (1 - (Math.abs(across) / wide) ** 2) * (1 - up * 0.72) * (4.4 + heat * 2.4);
          if (level > 0.2) surface.set(x, y, cellOf(dark && rise < 11 * heat && Math.abs(across) < wide * 0.7 ? ACCENT : INK, dither(x, y, level)));
        }
      }
      if (dark) {
        surface.z = 4;
        const pulse = heat * (0.8 + noise1(time * 1.3, 7) * 0.4);
        for (let x = Math.round(crater.x - crater.half); x <= crater.x + crater.half; x += 1) for (let y = 0; y < 4; y += 1) surface.set(x, crater.y + 1 + y + Math.round(Math.sin(x * 1.3)), cellOf(y ? GLOW : ACCENT, Math.round((8 - y * 1.4) * pulse)));
        // Two veins of lava find their way down.
        for (const [start, lean, long] of [[-2, -0.42, 0.5], [3, 0.5, 0.72]]) for (let step = 0; step < (plain - crater.y) * long; step += 1) {
          const x = crater.x + start + step * lean + (noise1(step / 5, start + 30) - 0.5) * 7, bright = noise1(step / 4 - time * 0.7, start + 9);
          surface.set(x, crater.y + 5 + step, cellOf(bright > 0.55 ? ACCENT : GLOW, Math.round((3 + bright * 5) * (1 - step / ((plain - crater.y) * long)) * pulse + 0.4)));
        }
      }

      // The lake keeps the moon and the fire of the mountain, in short strokes that come and go.
      surface.z = 5;
      const shimmer = (center: number, spread: number, pigment: number, tone: number) => {
        for (let y = shore + 2; y < rows; y += 1) {
          const near = (y - shore) / (rows - shore), half = spread * (0.45 + near * 1.1);
          for (let x = Math.round(center - half); x <= center + half; x += 1) {
            const stroke = noise2(x / (3.4 + near * 7) + y * 7.3, time * 0.32 + y * 1.7, 61), fade = 1 - ((x - center) / half) ** 2;
            if (stroke > 0.56) surface.light(x, y, cellOf(pigment, Math.round(tone * fade * (0.55 + stroke * 0.6))));
          }
        }
      };
      shimmer(cols * 0.76, 15 * scale, INK, 5);
      if (dark) { shimmer(crater.x, 13 * scale, GLOW, 5 * heat); shimmer(crater.x, 5 * scale, ACCENT, 7 * heat); }

      // The herd takes minutes to cross.
      surface.z = 6;
      const walk = time * 0.55, span = cols + 130;
      sauropod(surface, ((walk * 0.8 + cols * 0.16) % span) - 60, plain + 6, 0.62 * scale, walk * 1.1, 1, 3, 0);
      sauropod(surface, ((walk * 0.8 + cols * 0.16 - 34) % span) - 60, plain + 7, 0.42 * scale, walk * 1.5, 1, 3, 0);
      surface.z = 7;
      const drink = ramp(0.35, 0.75, noise1(time / 13, 77));
      sauropod(surface, cols * 0.65 + Math.sin(time * 0.02) * 6, plain + 15 * scale, 1.08 * scale, Math.sin(time * 0.02) * 4, -1, 4, drink);

      // Wings pass high above.
      surface.z = 8;
      const turn = Math.floor(time / 41), at = (time - turn * 41) / 41;
      for (let index = 0; index < 2; index += 1) surface.sprite(wings[Math.floor(time * 1.6 + index) % 5 < 3 ? 1 : 0], -40 - index * 26 + at * (cols + 100), rows * (0.3 + hash(turn, 4) * 0.1) + index * 9 + Math.sin(time * 0.5 + index) * 2);

      // Leaves close by, moved by the same breeze.
      const sway = Math.sin(time * 0.5) * 1.1;
      surface.z = 8;
      if (wide) palm(surface, Math.round(cols * 0.155), ground(cols * 0.155) + 3, 62 * scale, 0.1, 3, 5, sway);
      palm(surface, Math.round(cols * 0.05), ground(cols * 0.05) + 3, 88 * scale, 0.07, 4, 9, sway * 1.2);
      palm(surface, Math.round(cols * 0.965), ground(cols * 0.965) + 3, 74 * scale, -0.09, 4, 13, sway);
      surface.z = 11;
      for (const [x, size, tone, seed] of [[0.01, 25, 4, 2], [0.115, 18, 3, 4], [0.215, 12, 3, 6], [0.985, 26, 4, 8], [0.91, 15, 3, 10]]) fernBush(surface, Math.round(x * cols), ground(x * cols) + 4, size * scale, tone, seed, sway * 0.7);

      surface.z = 10;
      const feet = Math.round(ground(rock + 8) + 3 - 13 * scale) + 1, resting = mood.busy + mood.asking < 0.1;
      drawMascot(surface, mascot, mood.asking > 0.5 ? "cheer" : resting ? "nap" : "stand", rock + 4, feet, { blink: blinking(time, 8), flip: true });
      if (resting) drawSnore(surface, rock - 2, feet - 16, time);
      questionMark(surface, rock - 8, feet - mascotTall + 2, time, mood.asking);
    },
  };
}) satisfies SceneFactory;
