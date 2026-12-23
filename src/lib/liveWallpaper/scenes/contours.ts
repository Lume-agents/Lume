import type { SceneFactory } from "../scene";
import { ACCENT, cellOf, GLOW, INK, mix, swell } from "../surface";

/** The quiet one: contour lines of a landscape that takes its time to change. */
export default (function contours({ cols, rows }) {
  // Heights are worked out every third cell and smoothed in between: the shapes are far larger than that.
  const pitch = 3, wide = Math.ceil(cols / pitch) + 2, high = Math.ceil(rows / pitch) + 2;
  // One column and one row past the edge, so the lines run all the way out.
  const across = cols + 1, level = new Int16Array(across * (rows + 1)), coarse = new Float32Array(wide * high), interval = 0.105;
  const height = (x: number, y: number, time: number) => {
    const bend = swell(x / 95 + time * 0.0024, y / 95, 5) * 0.9;
    return swell(x / 64 + bend + time * 0.003, y / 50 - time * 0.0042, 9) + swell(x / 27 - time * 0.0036, y / 24 + bend, 13) * 0.3;
  };
  let levelAt = NaN;
  return {
    still(surface) {
      for (let y = 6; y < rows; y += 12) for (let x = 6; x < cols; x += 12) surface.set(x, y, cellOf(INK, 1));
    },
    live(surface, time, mood) {
      const slow = Math.floor(time * 2) / 2;
      // Twice a second is plenty for a landscape; in between the same lines are drawn again.
      if (slow !== levelAt) for (let y = 0; y < high; y += 1) for (let x = 0; x < wide; x += 1) coarse[y * wide + x] = height(x * pitch, y * pitch, slow);
      if (slow !== levelAt) for (let y = 0; y <= rows; y += 1) for (let x = 0; x <= cols; x += 1) {
        const cx = (x / pitch) | 0, cy = (y / pitch) | 0, u = x / pitch - cx, v = y / pitch - cy, at = cy * wide + cx;
        level[y * across + x] = Math.floor(mix(mix(coarse[at], coarse[at + 1], u), mix(coarse[at + wide], coarse[at + wide + 1], u), v) / interval);
      }
      levelAt = slow;
      const strong = 4 + Math.round(mood.busy * 2);
      for (let y = 0; y < rows; y += 1) for (let x = 0; x < cols; x += 1) {
        const here = level[y * across + x], right = level[y * across + x + 1], below = level[(y + 1) * across + x];
        if (here === right && here === below) continue;
        const line = Math.max(here, right, below);
        surface.set(x, y, line === 3 ? cellOf(ACCENT, strong + 1) : line === -3 ? cellOf(GLOW, strong) : cellOf(INK, line % 3 === 0 ? 3 : 2));
      }
    },
  };
}) satisfies SceneFactory;
