import { blinking, drawMascot } from "../mascot";
import type { SceneFactory } from "../scene";
import { ACCENT, cellOf, clamp, dither, GLOW, hash, INK, noise1, noise2, sprite, type Surface } from "../surface";

/** A pond seen from above: carp gliding under the lilies, rings on the water, blossoms falling from a branch. */

const lotus = sprite(`
  ........f........
  ....f..fhf..f....
  ...fhf.fhf.fhf...
  .f.fhhffhffhhf.f.
  fhf.fhhfhfhhf.fhf
  fhhf.fhhhhhf.fhhf
  .fhhffhhGhhffhhf.
  ..fhhhfGGGfhhhf..
  ....fhhhfhhhf....
  ......fffff......`);
const bud = sprite(`
  ..f..
  .fhf.
  .fhf.
  fhhhf
  .fff.`);
const blossoms = [sprite(`
  ..gg.gg..
  .ggg.ggg.
  .gghGhgg.
  ..hGGGh..
  .gghGhgg.
  .ggg.ggg.
  ..gg.gg..`), sprite(`
  .ff.ff.
  ffhffhf
  .fhGhf.
  ffhffhf
  .ff.ff.`), sprite(`
  .f.
  fgf
  .f.`)];

interface Carp { cx: number; cy: number; rx: number; ry: number; speed: number; phase: number; length: number; pattern: number; twist: number }

export default (function pond({ cols, rows, dark, mascot }) {
  const wide = cols >= 130, size = clamp(Math.min(cols / 236, rows / 150), 0.55, 1.2);
  const pads = ([[0.045, 0.2, 17, 0.5], [0.15, 0.36, 12, 2.5], [0.02, 0.47, 12, 4.3], [0.165, 0.12, 9, 5.6], [0.235, 0.24, 6, 1.2], [0.05, 0.86, 16, 5.3], [0.155, 0.96, 12, 2.1], [0.21, 0.82, 7, 4.4], [0.97, 0.45, 13, 3.3], [0.895, 0.54, 8, 1.4]] as const)
    .map(([x, y, radius, notch], index) => ({ x: x * cols, y: y * rows, radius: radius * size, notch, index }));
  const carps: Carp[] = [
    { cx: 0.36, cy: 0.62, rx: 0.2, ry: 0.2, speed: 0.085, phase: 0, length: 44, pattern: 0, twist: 1 },
    { cx: 0.62, cy: 0.36, rx: 0.22, ry: 0.17, speed: -0.075, phase: 1.7, length: 38, pattern: 1, twist: 2 },
    { cx: 0.56, cy: 0.72, rx: 0.2, ry: 0.13, speed: 0.07, phase: 3.9, length: 32, pattern: 2, twist: 1 },
    { cx: 0.3, cy: 0.3, rx: 0.16, ry: 0.15, speed: -0.09, phase: 5.1, length: 27, pattern: 3, twist: 2 },
  ].slice(0, wide ? 4 : 3).map((carp) => ({ ...carp, cx: carp.cx * cols, cy: carp.cy * rows, rx: carp.rx * cols, ry: carp.ry * rows, length: carp.length * size }));
  const dock = { x: Math.round(cols * 0.78), y: Math.round(rows * 0.8) };

  /** Where a carp is at a moment; its body follows its own path. */
  const swim = (carp: Carp, at: number) => {
    const angle = at * carp.speed + carp.phase;
    return [carp.cx + Math.cos(angle) * carp.rx + Math.sin(angle * 2.3 + carp.phase) * carp.rx * 0.18, carp.cy + Math.sin(angle * carp.twist) * carp.ry * 0.9 + Math.cos(angle * 1.7) * carp.ry * 0.2] as const;
  };

  function paintCarp(surface: Surface, carp: Carp, time: number) {
    // Walk back along the path until the body is as long as the fish.
    const spine: Array<readonly [number, number]> = [swim(carp, time)];
    let walked = 0, at = time, [px, py] = spine[0];
    while (walked < carp.length && at > time - 90) { at -= 0.08; const [x, y] = swim(carp, at), step = Math.hypot(x - px, y - py); if (step < 0.4) continue; walked += step; spine.push([x, y]); px = x; py = y; }
    const count = spine.length - 1, girth = carp.length * 0.105;
    const normal = (index: number) => { const [ax, ay] = spine[Math.max(0, index - 2)], [bx, by] = spine[Math.min(count, index + 2)], far = Math.hypot(bx - ax, by - ay) || 1; return [-(by - ay) / far, (bx - ax) / far] as const; };
    const half = (t: number) => t < 0.1 ? girth * (0.45 + t * 5) : t < 0.42 ? girth * (0.95 + Math.sin(((t - 0.1) / 0.32) * Math.PI) * 0.12) : t < 0.8 ? girth * (0.95 - ((t - 0.42) / 0.38) * 0.68) : girth * (0.3 + (t - 0.8) * 5.6);
    const place = (index: number, across: number) => {
      const t = index / count, [nx, ny] = normal(index), wag = Math.sin(time * 2.7 - t * 4.6) * t * t * 2.6 * size;
      return [spine[index][0] + nx * (across + wag), spine[index][1] + ny * (across + wag)] as const;
    };
    const body = (fill: (t: number, across: number) => number, dx = 0, dy = 0) => {
      for (let index = 0; index <= count; index += 1) {
        const t = index / count, wide = half(t);
        for (let across = -wide; across <= wide; across += 0.5) {
          // The tail splits in two.
          if (t > 0.86 && Math.abs(across) < wide * (t - 0.86) * 5) continue;
          const [x, y] = place(index, across);
          surface.set(x + dx, y + dy, fill(t, across / wide));
        }
      }
    };
    body(() => 0, 0, 0);
    // Fins open and close behind the head.
    for (const [root, reach, sweep] of [[0.24, 1.35, 0.16], [0.56, 0.7, 0.12]]) for (const wing of [-1, 1]) {
      const open = reach * girth * (0.9 + Math.sin(time * 1.9 + wing) * 0.14);
      for (let out = 0; out < open; out += 0.5) for (let back = 0; back < sweep * (1 - out / open * 0.5); back += 0.02) {
        const index = Math.min(count, Math.round((root + (out / open) * sweep * 0.8 + back) * count)), [x, y] = place(index, wing * (half(root) + out));
        surface.set(x, y, cellOf(INK, back < 0.03 ? 5 : 3));
      }
    }
    body((t, across) => {
      if (t > 0.8) return cellOf(INK, Math.abs(across) > 0.75 ? 5 : 3);
      const patch = noise2(t * 5.2 + carp.pattern * 9 + 3, across * 0.9 + 4, 40 + carp.pattern);
      if (carp.pattern === 2) return cellOf(patch > 0.5 ? GLOW : ACCENT, Math.abs(across) > 0.72 ? 5 : 7);
      if (patch > 0.52 || t < 0.13 && carp.pattern === 0) return cellOf(carp.pattern === 1 ? GLOW : ACCENT, 8);
      return cellOf(INK, Math.abs(across) > 0.72 ? 5 : 7);
    });
  }

  function paintPad(surface: Surface, x: number, y: number, radius: number, notch: number) {
    surface.ellipse(x, y, radius + 1.3, radius * 0.8 + 1.3, 0);
    surface.ellipse(x, y, radius, radius * 0.8, (cx, cy) => {
      const dx = cx - x, dy = (cy - y) / 0.8, far = Math.hypot(dx, dy) / radius, angle = Math.atan2(Math.sin(Math.atan2(dy, dx) - notch), Math.cos(Math.atan2(dy, dx) - notch));
      if (Math.abs(angle) < 0.17 && far > 0.08) return 0;
      const vein = Math.abs((((angle + Math.PI) / (Math.PI * 2)) * 11) % 1 - 0.5) < 0.6 / (far * radius) && far > 0.16 && far < 0.84;
      const light = 0.5 - (dx + dy) / radius * 0.32;
      return cellOf(INK, vein ? 0 : far > 1 - 1.3 / radius ? 5 : dither(cx, cy, dark ? 2 + light * 2 : 4.2 - light * 2));
    });
  }

  return {
    still(surface) {
      // The branch overhead.
      surface.z = 9;
      const reach = cols * (wide ? 0.34 : 0.46), arms: Array<[number, number, number, number, number, number]> = [
        [cols + 4, rows * 0.02, cols - reach, rows * 0.15, 4, 3],
        [cols - reach * 0.4, rows * 0.075, cols - reach * 0.76, rows * 0.31, 2, 8],
        [cols - reach * 0.12, rows * 0.05, cols - reach * 0.2, rows * 0.33, 3, 12],
        [cols - reach * 0.62, rows * 0.09, cols - reach * 1.08, rows * 0.045, 2, 15],
      ];
      const along = ([x0, y0, x1, y1, , seed]: (typeof arms)[number], t: number) => [x0 + (x1 - x0) * t, y0 + (y1 - y0) * t + (noise1(t * 4, seed) - noise1(0, seed) * (1 - t) - 0.5 * t) * 10 * size] as const;
      for (const arm of arms) for (let step = 0; step < 10; step += 1) { const [ax, ay] = along(arm, step / 10), [bx, by] = along(arm, (step + 1) / 10); surface.line(ax, ay, bx, by, cellOf(INK, 5), Math.max(1, Math.round(arm[4] * (1 - step / 12)))); }
      for (let index = 0; index < 34 * size; index += 1) {
        const [x, y] = along(arms[index % 4], 0.12 + hash(index, 61) * 0.92), art = blossoms[hash(index, 63) < 0.42 ? 0 : hash(index, 63) < 0.72 ? 1 : 2];
        surface.sprite(art, x - art.width / 2 + (hash(index, 64) - 0.5) * 8, y - art.height / 2 + (hash(index, 65) - 0.5) * 8);
      }
      if (wide) {
        // A wooden dock, its boards running into the water.
        surface.z = 7;
        for (let y = dock.y; y < rows; y += 1) for (let x = dock.x; x < cols; x += 1) {
          const board = Math.floor((x - dock.x) / 9), seam = (x - dock.x) % 9 === 8, end = y - dock.y;
          surface.set(x, y, cellOf(INK, seam ? 0 : end < 1 ? 6 : end < 4 ? 2 : (y + Math.floor(hash(board, 5) * 40)) % 31 === 0 ? 0 : 3 + (hash(board, 7) < 0.4 ? 1 : 0)));
        }
        for (const x of [dock.x + 3, dock.x + 39]) { surface.rect(x - 1, dock.y - 7, 6, 14, 0); surface.rect(x, dock.y - 6, 4, 13, cellOf(INK, 5)); surface.rect(x, dock.y - 6, 4, 1, cellOf(INK, 7)); surface.rect(x, dock.y - 3, 4, 1, 0); }
      }
    },

    live(surface, time, mood) {
      // Glints on the water, coming and going.
      surface.z = 0;
      for (let index = 0; index < (cols * rows) / 520; index += 1) {
        const cycle = 6 + hash(index, 91) * 7, turn = Math.floor(time / cycle + hash(index, 92)), at = time / cycle + hash(index, 92) - turn, light = Math.sin(at * Math.PI);
        const x = hash(index, turn, 93) * cols, y = hash(index, turn, 94) * rows, long = (3 + hash(index, turn, 95) * 8) * light;
        for (let step = -long / 2; step < long / 2; step += 1) surface.set(x + step, y + (Math.abs(step) > long * 0.3 ? 1 : 0), cellOf(INK, light > 0.7 ? 2 : 1));
      }

      surface.z = 2;
      for (const carp of carps) paintCarp(surface, carp, time);

      // Rings, as if a drop fell; it drizzles while agents work.
      surface.z = 3;
      const rings = 2 + Math.round(mood.busy * 3);
      for (let index = 0; index < rings; index += 1) {
        const cycle = 9 + hash(index, 71) * 5, turn = Math.floor(time / cycle + index * 0.37), at = time / cycle + index * 0.37 - turn;
        const x = hash(index, turn, 72) * cols, y = hash(index, turn, 73) * rows, widest = (12 + hash(index, turn, 74) * 18) * size;
        for (const lag of [0, 0.15, 0.29]) {
          const grown = (at - lag) / 0.7;
          if (grown <= 0 || grown > 1) continue;
          const radius = widest * grown ** 0.75, steps = Math.ceil(radius * 7), tone = Math.round((1 - grown) * 6 - lag * 5);
          if (tone > 0) for (let step = 0; step < steps; step += 1) { const angle = (step / steps) * Math.PI * 2; surface.light(x + Math.cos(angle) * radius, y + Math.sin(angle) * radius * 0.8, cellOf(INK, tone)); }
        }
      }

      // Lily pads rock on the water.
      surface.z = 5;
      for (const pad of pads) {
        const x = pad.x + Math.sin(time * 0.25 + pad.index) * 0.9, y = pad.y + Math.cos(time * 0.21 + pad.index * 2) * 0.7;
        paintPad(surface, x, y, pad.radius, pad.notch + Math.sin(time * 0.11 + pad.index) * 0.05);
        if (pad.index === 1 || pad.index === 5) surface.sprite(lotus, x - 8, y - 7);
        else if (pad.index === 8) surface.sprite(bud, x - 2, y - 3);
      }

      // Petals let go of the branch and drift away.
      surface.z = 8;
      for (let index = 0; index < 10; index += 1) {
        const cycle = 34 + hash(index, 81) * 20, turn = Math.floor(time / cycle + hash(index, 82)), at = time / cycle + hash(index, 82) - turn;
        const x = cols * (0.72 + hash(index, turn, 83) * 0.28) - at * cols * (0.5 + hash(index, 84) * 0.3) + Math.sin(time * 0.5 + index) * 2, y = rows * 0.1 + at * rows * (0.5 + hash(index, 85) * 0.45);
        surface.set(x, y, cellOf(ACCENT, 7)); surface.set(x + 1, y, cellOf(ACCENT, 5)); if (index % 2) surface.set(x, y + 1, cellOf(ACCENT, 5));
      }

      if (!wide) return;
      surface.z = 10;
      drawMascot(surface, mascot, "sit", dock.x + 13, dock.y + 9, { blink: blinking(time, 6) || (mood.busy + mood.asking < 0.1 && Math.floor(time / 5) % 2 === 0), flip: true });
      // It throws crumbs when an agent needs you.
      if (mood.asking > 0.5) for (let index = 0; index < 5; index += 1) { const at = (time * 0.7 + index * 0.2) % 1; surface.rect(dock.x + 8 - at * 18, dock.y - 2 - Math.sin(at * Math.PI) * 9 + at * 4, 1, 1, cellOf(ACCENT, 8)); }
    },
  };
}) satisfies SceneFactory;
