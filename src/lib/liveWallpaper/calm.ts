import { CALM_LEVELS } from "./palette";
import { dither, ramp } from "./surface";

/** A place with text over the picture, in cells. */
export interface CalmArea { left: number; top: number; right: number; bottom: number }

/** How far the picture takes to come back around a calm area, in cells. */
const SOFT = 15;

/**
 * The calm level of every cell: the last one only where people read, and the others falling off around it in the
 * same dithered dots the pictures are made of.
 */
export function calmMap(cols: number, rows: number, areas: ReadonlyArray<CalmArea>): Uint8Array {
  const map = new Uint8Array(cols * rows), most = CALM_LEVELS - 1;
  for (const { left, top, right, bottom } of areas) {
    const x0 = Math.max(0, Math.floor(left - SOFT)), x1 = Math.min(cols, Math.ceil(right + SOFT));
    const y0 = Math.max(0, Math.floor(top - SOFT)), y1 = Math.min(rows, Math.ceil(bottom + SOFT));
    for (let y = y0; y < y1; y += 1) {
      const dy = Math.max(top - y, y + 1 - bottom, 0);
      for (let x = x0; x < x1; x += 1) {
        const dx = Math.max(left - x, x + 1 - right, 0), away = dx && dy ? Math.hypot(dx, dy) : dx + dy;
        const level = away ? Math.min(most - 1, dither(x, y, most * ramp(SOFT, 0, away))) : most, index = y * cols + x;
        if (level > map[index]) map[index] = level;
      }
    }
  }
  return map;
}
