import { ACCENT, GLOW, MASCOT, PIGMENTS, TONES } from "./surface";
import type { MascotVariant } from "$lib/effortMood";
import { blend, contrast, fromOklch, luminance, toOklch, type Rgb } from "$lib/color";

export { blend, contrast, type Rgb };

/** The theme as a wallpaper sees it, already resolved to plain colors. */
export interface WallpaperTheme {
  /** Dark backdrops see the scenes at night, light ones by day. */
  dark: boolean;
  /** The color the picture is drawn with: that of the text in the chats, unless it would not show up. */
  ink: Rgb;
  accent: Rgb;
  /** What the picture is painted on: one color, or the ones a gradient goes through. */
  backdrop: Rgb[];
  /** Only ink: the accent and its glow turn into ink as well. The mascot keeps its colors. */
  mono: boolean;
  mascot: MascotVariant;
  /** How strong the picture is, 0..1. */
  strength: number;
}

/** Cell values, counting the empty one. */
export const CELLS = PIGMENTS * TONES + 1;
/** Where there is text the picture steps back: level 0 is the open picture, the last one lies under a conversation. */
export const CALM_LEVELS = 4;
/** One color per cell value (index 0 is the empty cell), and its opacity at each calm level. */
export interface WallpaperPalette { colors: Rgb[]; alphas: number[][] }

/** The accent's neighbor: warm accents lean to red, like embers, and cool ones to violet, like dusk. */
export function glowColor(accent: Rgb): Rgb {
  const [lightness, chroma, hue] = toOklch(accent);
  const degrees = ((hue * 180) / Math.PI + 360) % 360;
  const turn = degrees >= 15 && degrees < 112 ? -36 : degrees >= 112 && degrees < 200 ? 42 : 38;
  return fromOklch(lightness, chroma, hue + (turn * Math.PI) / 180);
}

/**
 * The picture goes by what it is painted on. It uses the color of the text, but a gradient chosen for the other color
 * mode can swallow that one; then it takes a light or a dark ink of its own, whichever shows up.
 */
export function inkOn(backdrop: Rgb[], text: Rgb): Pick<WallpaperTheme, "dark" | "ink"> {
  const light: Rgb = [242, 245, 246], deep: Rgb = [18, 21, 24];
  const faintest = (color: Rgb) => Math.min(...backdrop.map((under) => contrast(color, under)));
  const ink = faintest(text) >= 3 ? text : faintest(light) >= faintest(deep) ? light : deep;
  return { ink, dark: luminance(ink) > backdrop.reduce((sum, color) => sum + luminance(color), 0) / backdrop.length };
}

/** Text over the picture keeps this contrast even on top of its brightest dot… */
export const READABLE = 7;
/** …or this share of what the theme itself gives, where that is less than the ratio above allows for. */
const KEPT = 0.62;

/** How opaque a color may be under text before the text gets hard to read. */
export function readableAlpha(color: Rgb, ink: Rgb, backdrop: Rgb[]): number {
  let alpha = 1;
  for (const under of backdrop) {
    const wanted = Math.min(READABLE, contrast(ink, under) * KEPT), reads = (at: number) => contrast(ink, blend(under, color, at)) >= wanted;
    if (reads(alpha)) continue;
    let low = 0, high = alpha;
    for (let step = 0; step < 14; step += 1) { const middle = (low + high) / 2; if (reads(middle)) low = middle; else high = middle; }
    alpha = low;
  }
  return alpha;
}

const mascotColors: Record<MascotVariant, Rgb[]> = {
  // outline, dark, body, shade, light, highlight, eye, pupil
  new: [[23, 63, 36], [44, 106, 58], [59, 128, 73], [90, 168, 102], [124, 201, 133], [168, 226, 176], [244, 251, 246], [15, 36, 24]],
  classic: [[32, 50, 44], [88, 148, 112], [99, 165, 125], [99, 165, 125], [152, 196, 169], [152, 196, 169], [244, 251, 246], [32, 50, 44]],
};

// How solid each tone is, from a hint to a clear dot. Dark dots on a light page look heavier, so ink is thinner there.
const inkDark = [0.13, 0.2, 0.28, 0.37, 0.47, 0.58, 0.7, 0.84];
const inkLight = [0.12, 0.18, 0.25, 0.33, 0.42, 0.52, 0.62, 0.74];
const colorDark = [0.2, 0.3, 0.4, 0.51, 0.62, 0.74, 0.86, 1];
const colorLight = [0.2, 0.3, 0.41, 0.53, 0.65, 0.77, 0.88, 1];

// What is left of the picture at each calm level.
const calmShare = [1, 0.74, 0.5, 0.32];

export function wallpaperPalette(theme: WallpaperTheme): WallpaperPalette {
  const colors: Rgb[] = [[0, 0, 0]], open = [0];
  const glow = glowColor(theme.accent), solid = 0.4 + theme.strength * 0.6;
  for (let pigment = 0; pigment < PIGMENTS; pigment += 1) {
    for (let tone = 0; tone < TONES; tone += 1) {
      // The mascot is the one solid thing in the picture, so it fades less than the dots around it.
      if (pigment === MASCOT) { colors.push(mascotColors[theme.mascot][tone]); open.push(solid); continue; }
      const colored = !theme.mono && (pigment === ACCENT || pigment === GLOW);
      colors.push(colored ? (pigment === ACCENT ? theme.accent : glow) : theme.ink);
      open.push((colored ? (theme.dark ? colorDark : colorLight) : theme.dark ? inkDark : inkLight)[tone] * theme.strength);
    }
  }
  const limits = colors.map((color) => readableAlpha(color, theme.ink, theme.backdrop));
  return {
    colors,
    alphas: calmShare.map((share, level) => open.map((alpha, cell) => (level === CALM_LEVELS - 1 ? Math.min(alpha * share, limits[cell]) : alpha * share))),
  };
}

export type WallpaperTexture = "dots" | "pixels";

/** Dot radius per tone, as a share of the cell: brighter dots are also larger, like a halftone print. */
const dotRadius = [0.2, 0.23, 0.26, 0.29, 0.32, 0.345, 0.37, 0.395];

/**
 * How much of a cell's pixel is covered, 0..1. The mascot is drawn with whole cells, so it reads as one solid
 * character among the dots. Cells too small for a dot are filled, about as bright as the dot would look.
 */
export function coverage(cell: number, size: number, x: number, y: number, texture: WallpaperTexture): number {
  if (!cell) return 0;
  if ((((cell - 1) / TONES) | 0) === MASCOT) return 1;
  const radius = dotRadius[(cell - 1) % TONES];
  if (size < 3) return Math.min(1, Math.PI * radius * radius * 1.9);
  if (texture === "pixels") {
    const gap = Math.max(1, Math.round(size * 0.14));
    return x < size - gap && y < size - gap ? 1 : 0;
  }
  const center = (size - 1) / 2;
  return Math.min(1, Math.max(0, radius * size + 0.5 - Math.hypot(x - center, y - center)));
}

/** Every cell value at every calm level as square tiles of `size` pixels, one after the other: straight RGBA. */
export function wallpaperTiles(palette: WallpaperPalette, size: number, texture: WallpaperTexture): Uint8ClampedArray {
  const tiles = new Uint8ClampedArray(CALM_LEVELS * CELLS * size * size * 4);
  for (let level = 0, offset = 0; level < CALM_LEVELS; level += 1) {
    for (let cell = 0; cell < CELLS; cell += 1) {
      const [red, green, blue] = palette.colors[cell], alpha = palette.alphas[level][cell];
      for (let y = 0; y < size; y += 1) for (let x = 0; x < size; x += 1, offset += 4) {
        const covered = coverage(cell, size, x, y, texture) * alpha;
        if (covered <= 0) continue;
        tiles[offset] = red; tiles[offset + 1] = green; tiles[offset + 2] = blue; tiles[offset + 3] = Math.round(covered * 255);
      }
    }
  }
  return tiles;
}
