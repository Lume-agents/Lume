/**
 * How hard the agent will think, as the mascot shows it: each reasoning effort maps to one of seven
 * poses, from napping to transcending. Efforts are named differently per agent, so the pose follows
 * the name when it is a known one and the slider position otherwise.
 */

export type EffortTier = 0 | 1 | 2 | 3 | 4 | 5 | 6;
export type MascotVariant = "classic" | "new";

const namedTiers: Record<string, EffortTier> = {
  none: 0,
  off: 0,
  minimal: 0,
  low: 1,
  "": 2,
  default: 2,
  inherit: 2,
  auto: 2,
  medium: 2,
  high: 3,
  xhigh: 4,
  "extra-high": 4,
  max: 5,
  ultra: 6,
  ultracode: 6,
};

export function effortTier(effort: string, efforts: readonly string[] = []): EffortTier {
  const named = namedTiers[effort.trim().toLowerCase()];
  if (named !== undefined) return named;
  const index = efforts.indexOf(effort);
  if (index < 0 || efforts.length < 2) return 2;
  return Math.round((index / (efforts.length - 1)) * 5) as EffortTier;
}

/** The color of an effort, from a calm green to the red of max and the violet of ultra. */
export function effortTone(effort: string): string {
  switch (effort.toLowerCase()) {
    case "ultra":
    case "ultracode": return "#9a70e8";
    case "max": return "#d85c64";
    case "xhigh": return "#e6813f";
    case "high": return "#ed9a48";
    case "medium": return "#eeb561";
    case "low": return "#43b47d";
    default: return "#4e98ca";
  }
}

export function normalizeMascot(value: unknown): MascotVariant {
  return value === "classic" ? "classic" : "new";
}

/** 4×4 ordered dither: the trail behind the slider fills in a pixel pattern, sparse far from the knob. */
const bayer = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];

export type TrailCell = { lit: boolean; strength: number; mix: number };

/**
 * One cell of the dotted trail. `position` and `progress` run from 0 to 1; cells behind the knob light up
 * more densely and brightly the closer they are to it.
 */
export function trailCell(column: number, row: number, position: number, progress: number): TrailCell {
  if (progress <= 0 || position > progress + 1e-6) return { lit: false, strength: 0, mix: 0 };
  const closeness = Math.pow(position / progress, 1.6);
  const threshold = (bayer[(row % 4) * 4 + (column % 4)] + 0.5) / 16;
  return { lit: threshold < closeness * 0.94 + 0.06, strength: 0.32 + closeness * 0.68, mix: position / progress };
}

function channels(hex: string): [number, number, number] {
  const value = hex.replace("#", "");
  const full = value.length === 3 ? value.split("").map((part) => part + part).join("") : value;
  return [0, 2, 4].map((start) => parseInt(full.slice(start, start + 2), 16)) as [number, number, number];
}

/** A color between two hex colors, `amount` 0 being `from`. */
export function mixHex(from: string, to: string, amount: number): string {
  const a = channels(from);
  const b = channels(to);
  const t = Math.max(0, Math.min(1, amount));
  return `#${a.map((value, index) => Math.round(value + (b[index] - value) * t).toString(16).padStart(2, "0")).join("")}`;
}
