import { ACCENT, cellOf, dither, fbm, hash, INK, noise1, pigmentOf, ramp, sprite, threshold, toneOf, type Surface } from "./surface";

/** Things more than one scene uses: skies, clouds, trees, lights and small signs. */

/** Scattered stars; the live ones come back from `twinkle`. */
export function stars(surface: Surface, bottom: number, density: number, seed: number) {
  for (let y = 0; y < bottom; y += 1) {
    const thin = 1 - (y / bottom) * 0.75;
    for (let x = 0; x < surface.cols; x += 1) {
      const pick = hash(x, y, seed);
      if (pick < density * thin) surface.set(x, y, cellOf(INK, 1 + Math.floor(hash(x, y, seed + 1) ** 2 * 5)));
    }
  }
}
/** A few stars that brighten into a small cross and fade again. */
export function twinkle(surface: Surface, count: number, bottom: number, time: number, seed: number) {
  for (let index = 0; index < count; index += 1) {
    const cycle = 7 + hash(index, 5, seed) * 9, at = time / cycle + hash(index, 6, seed), turn = Math.floor(at);
    const x = Math.floor(hash(index, turn, seed + 1) * surface.cols), y = Math.floor(hash(index, turn, seed + 2) * bottom);
    const light = Math.sin((at - turn) * Math.PI) ** 2;
    surface.light(x, y, cellOf(INK, Math.round(light * 7)));
    if (light > 0.72) for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) surface.light(x + dx, y + dy, cellOf(INK, 2));
  }
}
/** Once in a while, a star falls. */
export function shootingStar(surface: Surface, bottom: number, time: number, seed: number, every = 23) {
  const turn = Math.floor(time / every), at = time - turn * every - hash(turn, 1, seed) * (every - 3);
  if (at < 0 || at > 1.3) return;
  const x = surface.cols * (0.25 + hash(turn, 2, seed) * 0.6) - at * 46, y = bottom * (0.1 + hash(turn, 3, seed) * 0.35) + at * 17;
  for (let step = 0; step < 15; step += 1) surface.light(x + step * 1.05, y - step * 0.39, cellOf(INK, 8 - Math.floor(step / 2) - (at > 0.9 ? 3 : 0)));
}

/** The moon at night, the sun by day, with a faint halo. */
export function moonOrSun(surface: Surface, cx: number, cy: number, radius: number, dark: boolean) {
  for (let y = Math.floor(cy - radius * 2.1); y <= cy + radius * 2.1; y += 1) {
    for (let x = Math.floor(cx - radius * 2.1); x <= cx + radius * 2.1; x += 1) {
      const far = Math.hypot(x - cx, y - cy) / radius;
      if (far > 1.12) surface.light(x, y, cellOf(dark ? INK : ACCENT, dither(x, y, ramp(2.1, 1.1, far) * 1.25)));
    }
  }
  surface.disc(cx, cy, radius, (x, y) => {
    if (!dark) return cellOf(ACCENT, 5);
    const crater = fbm(x / (radius * 0.55), y / (radius * 0.55), 3, 2);
    return cellOf(INK, crater > 0.6 ? 4 : crater > 0.5 ? 5 : 6);
  });
}

/**
 * A flat-bottomed cloud made of puffs: a brighter rim on top, thinning out below, and a streak trailing under it.
 * It veils the sun or the moon as it passes, rather than cutting a piece out.
 */
export function cloud(surface: Surface, left: number, base: number, width: number, seed: number, tone: number) {
  const count = Math.max(3, Math.round(width / 9)), x0 = Math.round(left), y0 = Math.round(base);
  const puffs = Array.from({ length: count }, (_, index) => {
    const center = (index + 0.5) / count;
    // No puff reaches past the ends, so the cloud tapers off on both sides.
    return { center: center * width, radius: Math.min(center * width + 1, (1 - center) * width + 1, (width / count) * (0.78 + hash(index, 1, seed) * 0.62) * (1 - Math.abs(center - 0.5) * 0.85)) };
  });
  for (let step = 0; step < width; step += 1) {
    let tall = 0;
    for (const { center, radius } of puffs) { const reach = radius * radius - (step - center) ** 2; if (reach > 0) tall = Math.max(tall, Math.sqrt(reach)); }
    tall = Math.round(tall);
    for (let row = 0; row < tall; row += 1) {
      const x = x0 + step, y = y0 - row, level = row >= tall - 1 ? tone + 1.2 : tone * (0.35 + (0.75 * row) / tall), behind = surface.get(x, y);
      surface.set(x, y, toneOf(behind) > 3 ? cellOf(pigmentOf(behind), toneOf(behind) - (row >= tall - 1 ? 1 : 2)) : cellOf(INK, dither(x, y, level)));
    }
  }
  const trail = Math.round(width * (0.3 + hash(9, 2, seed) * 0.3)), from = Math.round(width * (0.15 + hash(9, 3, seed) * 0.4));
  for (let step = 0; step < trail; step += 1) if (threshold(x0 + from + step, 3) < 0.8) surface.light(x0 + from + step, y0 + 2, cellOf(INK, Math.max(1, Math.round(tone * 0.8))));
}

/** A curved leaf from its root to its tip, widest in the middle, with the midrib left dark. */
export function blade(surface: Surface, x0: number, y0: number, x1: number, y1: number, width: number, bend: number, fill: number, rib = true) {
  const length = Math.hypot(x1 - x0, y1 - y0), steps = Math.ceil(length * 1.4);
  const nx = -(y1 - y0) / length, ny = (x1 - x0) / length, cx = (x0 + x1) / 2 + nx * bend * length, cy = (y0 + y1) / 2 + ny * bend * length;
  const at = (t: number) => [(1 - t) ** 2 * x0 + 2 * t * (1 - t) * cx + t * t * x1, (1 - t) ** 2 * y0 + 2 * t * (1 - t) * cy + t * t * y1];
  for (let step = 0; step <= steps; step += 1) {
    const t = step / steps, [x, y] = at(t), half = width * 0.5 * Math.sin(Math.PI * Math.min(1, t * 0.94 + 0.03)) ** 0.8;
    for (let side = -half; side <= half; side += 0.7) surface.set(x + nx * side, y + ny * side, fill);
  }
  if (rib) for (let step = Math.round(steps * 0.12); step <= steps * 0.8; step += 1) { const [x, y] = at(step / steps); surface.set(x, y, 0); }
}

/** A feathered leaf, as on palms and ferns: a drooping spine with a leaflet hanging from it every few steps. */
export function frond(surface: Surface, x: number, y: number, angle: number, length: number, droop: number, tone: number, comb = 0.3, every = 2) {
  const dx = Math.cos(angle), dy = Math.sin(angle), steps = Math.ceil(length * 1.2);
  for (let step = 0; step <= steps; step += 1) {
    const t = step / steps, px = x + dx * length * t, py = y + dy * length * t + droop * length * t * t;
    const hang = length * comb * Math.sin(Math.PI * Math.min(1, t * 0.88 + 0.1));
    if (step % every === 0) {
      surface.line(px, py + 1, px + dx * hang * 0.5, py + hang, cellOf(INK, tone));
      surface.line(px, py - 1, px + dx * hang * 0.6, py - hang * 0.42, cellOf(INK, tone));
    }
    surface.set(px, py, cellOf(INK, tone + 1));
  }
}

/**
 * A conifer: skirts of branches stacked on a trunk, lit from one side (`light` is -1 for the left, 1 for the right).
 * A dark edge around it keeps a tree readable in front of another one.
 */
export function pine(surface: Surface, x: number, ground: number, height: number, light: number, tone: number, seed = 0) {
  const tiers = Math.max(3, Math.round(height / 8)), trunk = Math.max(2, Math.round(height * 0.07)), crown = height - trunk, step = crown / tiers;
  const skirt = (tier: number, grow: number, fill: (across: number) => number) => {
    const top = ground - height + tier * step * 0.93, deep = step * (tier === 0 ? 1.25 : 1.6), wide = 1.6 + ((tier + 1) / tiers) * height * 0.2;
    for (let row = -grow; row < deep + grow; row += 1) {
      const half = (Math.max(0, row) / deep) * wide + 0.4 + grow, y = Math.round(top + row), ragged = row > deep - 2;
      for (let across = -Math.round(half); across <= Math.round(half); across += 1) {
        // Branch tips hang unevenly.
        if (ragged && !grow && hash(Math.round(x) + (across >> 1), tier, seed) < 0.42) continue;
        surface.set(x + across, y, fill(across / (half || 1)));
      }
    }
  };
  for (let tier = tiers - 1; tier >= 0; tier -= 1) skirt(tier, 1, () => 0);
  surface.rect(x - (trunk >> 2), ground - trunk, Math.max(1, trunk >> 1), trunk, cellOf(INK, Math.max(1, tone - 1)));
  for (let tier = tiers - 1; tier >= 0; tier -= 1) {
    // Each skirt throws a shadow on the one below.
    const bottom = Math.round(ground - height + tier * step * 0.93 + step * (tier === 0 ? 1.25 : 1.6)), wide = Math.round(1.6 + ((tier + 1) / tiers) * height * 0.2);
    if (tier < tiers - 1) for (let across = -wide + 1; across < wide; across += 1) surface.set(x + across, bottom, 0);
    skirt(tier, 0, (across) => cellOf(INK, across * light > 0.2 ? tone + 2 : across * light > -0.25 ? tone : Math.max(1, tone - 1)));
  }
}

/** Smoke leaving a chimney or a fire: loose dots that widen and thin out. */
export function smoke(surface: Surface, x: number, y: number, height: number, time: number, strength: number, seed = 0, drift = 0.35) {
  for (let rise = 0; rise < height; rise += 1) {
    const up = rise / height, spread = 1 + up * height * 0.13;
    const center = x + rise * drift + (noise1(rise / 11 - time * 0.45, seed) - 0.5) * (3 + up * 10);
    for (let across = -Math.ceil(spread); across <= Math.ceil(spread); across += 1) {
      const body = noise1(rise / 5 - time * 1.1 + across * 0.35, seed + 9);
      const level = strength * (1 - up) * (1 - Math.abs(across) / (spread + 0.6)) * (0.35 + body) * 4;
      const cx = Math.round(center + across), cy = Math.round(y - rise);
      surface.light(cx, cy, cellOf(INK, dither(cx, cy, level)));
    }
  }
}

/** A string of bulbs hanging between hooks; each bulb breathes on its own. */
export function stringLights(surface: Surface, hooks: ReadonlyArray<readonly [number, number]>, sag: number, time: number, lit: boolean) {
  for (let span = 0; span + 1 < hooks.length; span += 1) {
    const [ax, ay] = hooks[span], [bx, by] = hooks[span + 1], length = bx - ax;
    for (let step = 0; step <= length; step += 1) {
      const t = step / length, x = ax + step, y = ay + (by - ay) * t + sag * 4 * t * (1 - t);
      surface.light(x, y, cellOf(INK, 2));
      if (step % 9 !== 5) continue;
      const seed = span * 40 + step, breath = 0.55 + 0.45 * Math.sin(time * (0.5 + hash(seed) * 0.5) + hash(seed, 2) * 6.3);
      const bulb = cellOf(lit ? ACCENT : INK, lit ? 5 + Math.round(breath * 3) : 4);
      for (const [dx, dy] of [[0, 1], [0, 2], [-1, 2], [1, 2], [0, 3]]) surface.set(x + dx, y + dy, bulb);
      if (lit) for (const [dx, dy] of [[-3, 2], [3, 2], [-2, 4], [2, 4], [0, 5], [-2, 0], [2, 0]]) surface.light(x + dx, y + dy, cellOf(ACCENT, breath > 0.5 ? 2 : 1));
    }
  }
}

const wings = [sprite(`
  5.....5
  .55.55.
  ...5...`), sprite(`
  .......
  5555555
  ...5...`)];
/** Distant birds crossing the sky together. */
export function birds(surface: Surface, y: number, time: number, seed: number, count = 4, every = 46) {
  const turn = Math.floor(time / every), at = (time - turn * every) / every;
  if (hash(turn, 4, seed) < 0.25) return;
  const lead = -30 + at * (surface.cols + 90), level = y * (0.7 + hash(turn, 5, seed) * 0.5);
  for (let index = 0; index < count; index += 1) {
    const rank = Math.ceil(index / 2), side = index % 2 ? 1 : -1;
    surface.sprite(wings[Math.floor(time * 2.2 + index * 0.7) % 2], lead - rank * 11, level + rank * side * 4 + Math.sin(time * 0.6 + index) * 1.2);
  }
}

const questionBubble = sprite(`
  .fffffffff.
  f_________f
  f___fff___f
  f__f___f__f
  f_____f___f
  f____f____f
  f_________f
  f____f____f
  f_________f
  .fffffffff.
  ..ff.......
  .f.........`);
/** The mascot asking for you: an agent waits for an answer. */
export function questionMark(surface: Surface, x: number, y: number, time: number, amount: number) {
  if (amount > 0.5) surface.sprite(questionBubble, x, y - 12 - (Math.floor(time * 1.4) % 2));
}

const digits = ["757/7.7/7.7/7.7/757", ".7./77./.7./.7./777", "777/..7/777/7../777", "777/..7/777/..7/777", "7.7/7.7/777/..7/..7", "777/7../777/..7/777", "777/7../777/7.7/777", "777/..7/..7/.7./.7.", "777/7.7/777/7.7/777", "777/7.7/777/..7/777"]
  .map((rows) => rows.replaceAll("5", "7").split("/"));
/** The time in 3×5 digits, 17 cells wide. */
export function clockDigits(surface: Surface, x: number, y: number, minutes: number, time: number, cell: number) {
  const hours = Math.floor(minutes / 60) % 24, rest = Math.floor(minutes) % 60;
  [Math.floor(hours / 10), hours % 10, Math.floor(rest / 10), rest % 10].forEach((digit, index) => {
    digits[digit].forEach((row, dy) => { for (let dx = 0; dx < 3; dx += 1) if (row[dx] !== ".") surface.set(x + index * 4 + (index > 1 ? 2 : 0) + dx, y + dy, cell); });
  });
  if (Math.floor(time) % 2 === 0) { surface.set(x + 8, y + 1, cell); surface.set(x + 8, y + 3, cell); }
}
