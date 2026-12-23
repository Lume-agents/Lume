import { contrast, hexColor, luminance, oklchHex, standingOut, toOklch, toRgb, toward } from "$lib/color";
import type { Backdrop, PanelStyle, Preferences, SurfacePalette } from "$lib/domain";
import { appearanceFontCss } from "$lib/fonts";
import { normalizeLiveWallpaper } from "$lib/liveWallpaper/settings";

export type AppearanceTheme = "lume" | "forest" | "ocean" | "violet" | "ember";

export const appearanceThemes: Array<{
  value: AppearanceTheme;
  label: string;
  accent: string;
  lightSurface: string;
  darkSurface: string;
}> = [
  { value: "lume", label: "Lume", accent: "#43b47d", lightSurface: "#e9eee8", darkSurface: "#14231c" },
  { value: "forest", label: "Forest", accent: "#8cbf54", lightSurface: "#e9eee3", darkSurface: "#182116" },
  { value: "ocean", label: "Ocean", accent: "#4ea6d8", lightSurface: "#e5edf0", darkSurface: "#101f28" },
  { value: "violet", label: "Violet", accent: "#9b82df", lightSurface: "#ece9f1", darkSurface: "#1b1726" },
  { value: "ember", label: "Ember", accent: "#d58a4b", lightSurface: "#f0e9e2", darkSurface: "#261a13" },
];

export type DarkBase = Preferences["darkBase"];
export type LightBase = Preferences["lightBase"];

/** `raised` is the color of menus and cards, a step above the panels; `shade` is what fades the quieter texts. */
type BasePigments = { canvas: string; surface: string; sidebar: string; ink: string; raised?: string; shade?: string };

/** Surfaces independent of the accent. "theme" keeps the tinted ones of the theme, and "backdrop" takes them from the Workspace's background. */
export const darkBases: Array<{ value: DarkBase; label: string; labelPt: string; pigments?: BasePigments }> = [
  { value: "backdrop", label: "Background", labelPt: "Do fundo" },
  { value: "theme", label: "Theme", labelPt: "Tema" },
  { value: "graphite", label: "Graphite", labelPt: "Grafite", pigments: { canvas: "#0f1011", surface: "#1a1c1e", sidebar: "#141618", ink: "#f2f3f4", raised: "#26292c" } },
  { value: "black", label: "Black", labelPt: "Preto", pigments: { canvas: "#000000", surface: "#000000", sidebar: "#000000", ink: "#f4f4f4", raised: "#161718" } },
  { value: "slate", label: "Slate", labelPt: "Ardósia", pigments: { canvas: "#0b1016", surface: "#151c25", sidebar: "#10161d", ink: "#eff3f8", raised: "#202a35" } },
  { value: "custom", label: "Custom", labelPt: "Personalizado" },
];
export const lightBases: Array<{ value: LightBase; label: string; labelPt: string; pigments?: BasePigments }> = [
  { value: "backdrop", label: "Background", labelPt: "Do fundo" },
  { value: "theme", label: "Theme", labelPt: "Tema" },
  { value: "white", label: "White", labelPt: "Branco", pigments: { canvas: "#f1f2f3", surface: "#ffffff", sidebar: "#eaecee", ink: "#0f1112" } },
  { value: "gray", label: "Gray", labelPt: "Cinza", pigments: { canvas: "#e3e5e8", surface: "#f3f4f5", sidebar: "#d8dbdf", ink: "#121416" } },
  { value: "beige", label: "Beige", labelPt: "Bege", pigments: { canvas: "#eee7da", surface: "#faf6ee", sidebar: "#e5dbc9", ink: "#17130e" } },
  { value: "custom", label: "Custom", labelPt: "Personalizado" },
];

export function normalizeDarkBase(value: string | undefined): DarkBase {
  return darkBases.some((base) => base.value === value) ? value as DarkBase : "theme";
}
export function normalizeLightBase(value: string | undefined): LightBase {
  return lightBases.some((base) => base.value === value) ? value as LightBase : "theme";
}

/** A step up from a surface, for the menus and cards on it. */
function raisedFrom(surface: string, dark: boolean): string {
  const [lightness, chroma, hue] = toOklch(toRgb(surface));
  return dark ? oklchHex(Math.max(0.2, lightness + 0.055), chroma * 1.08, hue) : toward(surface, "#ffffff", 40);
}

/** What the look of the panels depends on. A phone or an older computer may send only part of it. */
type AppearanceSource = Partial<Pick<Preferences, "appearanceTheme" | "accentColor" | "darkBase" | "lightBase" | "customDarkSurfaces" | "customLightSurfaces" | "backdrop"
  | "workspaceBackgroundColor" | "workspaceBackgroundOpacity" | "workspaceLightBackgroundColor" | "workspaceLightBackgroundOpacity" | "workspaceDarkBackgroundColor" | "workspaceDarkBackgroundOpacity">>;

const themeOf = (source: AppearanceSource) => appearanceThemes.find((item) => item.value === normalizeAppearanceTheme(source.appearanceTheme)) ?? appearanceThemes[0];
const themeSurface = (source: AppearanceSource, dark: boolean) => (dark ? themeOf(source).darkSurface : themeOf(source).lightSurface);
const ownCanvas = (source: AppearanceSource, dark: boolean) => hexColor(dark ? source.workspaceDarkBackgroundColor ?? source.workspaceBackgroundColor : source.workspaceLightBackgroundColor);

/**
 * Pigments a base contributes in one mode: a preset's own, the colors picked for "custom" (missing ones keep the theme's),
 * or the ones found in the background.
 */
function basePigments(source: AppearanceSource, dark: boolean): Partial<BasePigments> | undefined {
  const value = dark ? normalizeDarkBase(source.darkBase) : normalizeLightBase(source.lightBase);
  if (value === "backdrop") return backdropPigments(source, dark);
  if (value === "custom") {
    const palette = (dark ? source.customDarkSurfaces : source.customLightSurfaces) ?? {}, surface = hexColor(palette.surface);
    return { canvas: hexColor(palette.canvas), surface, sidebar: hexColor(palette.sidebar), ink: dark ? "#f2f3f4" : "#0f1112", raised: surface && raisedFrom(surface, dark) };
  }
  return (dark ? darkBases : lightBases).find((base) => base.value === value)?.pigments;
}

/** Inline custom properties for the chosen bases; empty when both modes follow the theme. */
export function appearanceBaseCss(source: AppearanceSource): string {
  const declarations: string[] = [];
  for (const mode of ["dark", "light"] as const) {
    const pigments = basePigments(source, mode === "dark");
    if (!pigments) continue;
    for (const [name, color] of [["canvas", pigments.canvas], ["surface", pigments.surface], ["sidebar", pigments.sidebar], ["raised", pigments.raised], ["ink-seed", pigments.ink], ["ink-shade", pigments.shade]]) {
      if (color) declarations.push(`--lume-${name}-${mode}:${color}`);
    }
  }
  return declarations.join(";");
}

/** The solid color and opacity behind the Workspace chats: a color picked for it, else the surface the base or tint gives. */
export function workspaceCanvas(preferences: AppearanceSource, dark: boolean): { color: string; opacity: number } {
  const color = ownCanvas(preferences, dark) ?? basePigments(preferences, dark)?.surface ?? themeSurface(preferences, dark);
  if (!dark) return { color, opacity: preferences.workspaceLightBackgroundOpacity ?? 96 };
  const older = !preferences.workspaceDarkBackgroundColor && preferences.workspaceBackgroundColor;
  return { color, opacity: (older ? preferences.workspaceBackgroundOpacity : preferences.workspaceDarkBackgroundOpacity) ?? 96 };
}

/** How much a background may shine in the dark, and the least it does by day, for the text of the chats to stay easy to read on it. */
const NIGHT_MOST = 0.062, DAY_LEAST = 0.6;

/** A background color as one mode shows it: untouched if text reads well on it, else the same hue with its lightness turned over. */
export function backdropColorIn(color: string, dark: boolean): string {
  const reads = (at: string) => (dark ? luminance(toRgb(at)) <= NIGHT_MOST : luminance(toRgb(at)) >= DAY_LEAST);
  if (reads(color)) return color;
  const [lightness, chroma, hue] = toOklch(toRgb(color));
  const soft = dark ? Math.min(chroma * 1.2, 0.09) : Math.min(chroma * 0.62, 0.05);
  let light = 1.12 - lightness, next = oklchHex(light, soft, hue);
  while (!reads(next) && light > 0 && light < 1) { light += dark ? -0.01 : 0.01; next = oklchHex(light, soft, hue); }
  return next;
}

/** The background with every color filled in, as one mode paints it. `spots` are the two lights of a mesh, leaning toward the accent. */
export type PaintedBackdrop = Backdrop & { from: string; to: string; spots: [string, string] };
export function paintedBackdrop(source: AppearanceSource, dark: boolean): PaintedBackdrop {
  const backdrop = normalizeBackdrop(source.backdrop), base = dark ? normalizeDarkBase(source.darkBase) : normalizeLightBase(source.lightBase);
  // Panels colored by the background cannot give it a color back, so there the theme does.
  const ground = ownCanvas(source, dark) ?? (base === "backdrop" ? undefined : basePigments(source, dark)?.surface) ?? themeSurface(source, dark);
  const accent = hexColor(source.accentColor) ?? themeOf(source).accent;
  const from = backdropColorIn(backdrop.from ?? ground, dark), to = backdropColorIn(backdrop.to ?? toward(ground, accent, 35), dark);
  return { ...backdrop, from, to, spots: [backdropColorIn(toward(to, accent, 45), dark), backdropColorIn(toward(from, accent, 25), dark)] };
}

/** Panels in the colors of the background, so the window looks lit by the same scene. A plain background leaves them to the theme. */
function backdropPigments(source: AppearanceSource, dark: boolean): BasePigments | undefined {
  const backdrop = paintedBackdrop(source, dark);
  if (backdrop.style === "solid") return undefined;
  const spots = [backdrop.from, backdrop.to].map((color) => toOklch(toRgb(color)));
  const [a, b] = [Math.cos, Math.sin].map((turn) => spots[0][1] * turn(spots[0][2]) * 0.4 + spots[1][1] * turn(spots[1][2]) * 0.6);
  const hue = Math.atan2(b, a), chroma = Math.hypot(a, b), tone = (lightness: number, share: number, most: number) => oklchHex(lightness, Math.min(chroma * share, most), hue);
  return dark
    ? { canvas: tone(0.16, 0.7, 0.032), surface: tone(0.222, 0.8, 0.04), sidebar: tone(0.19, 0.75, 0.036), raised: tone(0.278, 0.85, 0.046), ink: tone(0.965, 0.15, 0.01), shade: tone(0.62, 0.45, 0.032) }
    : { canvas: tone(0.945, 0.6, 0.022), surface: tone(0.982, 0.25, 0.009), sidebar: tone(0.93, 0.7, 0.026), raised: tone(0.995, 0.12, 0.004), ink: tone(0.2, 0.6, 0.03), shade: tone(0.58, 0.5, 0.03) };
}

/** How the panels around the chats are drawn: solid, translucent over the background, or translucent and loose from the edges. */
export const panelStyles: Array<{ value: PanelStyle; label: string; labelPt: string; hint: string; hintPt: string }> = [
  { value: "glass", label: "Glass", labelPt: "Vidro", hint: "The background shows through", hintPt: "O fundo aparece através deles" },
  { value: "floating", label: "Floating", labelPt: "Flutuantes", hint: "Loose cards over the background", hintPt: "Cartões soltos sobre o fundo" },
  { value: "solid", label: "Solid", labelPt: "Sólidos", hint: "Plain, edge to edge", hintPt: "Lisos, de ponta a ponta" },
];
export const clearestPanel = 40;
export const normalizePanelStyle = (value: string | undefined): PanelStyle => panelStyles.find((style) => style.value === value)?.value ?? "glass";
export const normalizePanelOpacity = (value: number | undefined) => (Number.isFinite(value) ? Math.max(clearestPanel, Math.min(100, Math.round(value as number))) : 78);

/** Accents to pick from at a glance, around the color wheel. */
export const accentChoices = ["#ef6f6c", "#ff8a6b", "#ff9a55", "#ffc068", "#e6c08c", "#bfe05f", "#8cbf54", "#43b47d", "#6ff0c0", "#7cc4d6", "#4ea6d8", "#6f8cff", "#a79bff", "#9b82df", "#c792ff", "#f28bb8"];

export type BackdropStyleOption = { value: Backdrop["style"]; label: string; labelPt: string };
export const backdropStyles: BackdropStyleOption[] = [
  { value: "solid", label: "Solid", labelPt: "Sólido" },
  { value: "linear", label: "Linear", labelPt: "Linear" },
  { value: "radial", label: "Radial", labelPt: "Radial" },
  { value: "mesh", label: "Mesh", labelPt: "Malha" },
];

export const backdropPresets: Array<{ id: string; label: string; labelPt: string; from: string; to: string; angle: number }> = [
  { id: "aurora", label: "Aurora", labelPt: "Aurora", from: "#0b2b26", to: "#241d4f", angle: 150 },
  { id: "dusk", label: "Dusk", labelPt: "Crepúsculo", from: "#2a1633", to: "#7a3b3b", angle: 165 },
  { id: "deep", label: "Deep sea", labelPt: "Mar profundo", from: "#04121c", to: "#0e4a5c", angle: 180 },
  { id: "ember", label: "Ember", labelPt: "Brasa", from: "#160c08", to: "#6a2f14", angle: 140 },
  { id: "indigo", label: "Indigo", labelPt: "Índigo", from: "#0a0e2a", to: "#2a3580", angle: 170 },
  { id: "plum", label: "Plum", labelPt: "Ameixa", from: "#170a22", to: "#53205c", angle: 155 },
  { id: "wine", label: "Wine", labelPt: "Vinho", from: "#1a080f", to: "#661d36", angle: 160 },
  { id: "moss", label: "Moss", labelPt: "Musgo", from: "#0b140b", to: "#32502a", angle: 175 },
  { id: "mocha", label: "Mocha", labelPt: "Mocha", from: "#14100d", to: "#4a3728", angle: 165 },
  { id: "steel", label: "Steel", labelPt: "Aço", from: "#0d1013", to: "#323b45", angle: 180 },
  { id: "dawn", label: "Dawn", labelPt: "Alvorada", from: "#f7e9dc", to: "#d7e6f2", angle: 160 },
  { id: "mint", label: "Mint", labelPt: "Menta", from: "#e8f3ec", to: "#cfe9e1", angle: 150 },
];

export function normalizeBackdrop(value: Partial<Backdrop> | undefined): Backdrop {
  const style = (["solid", "linear", "radial", "mesh"] as const).find((item) => item === value?.style) ?? "solid";
  const clamp = (input: number | undefined, fallback: number, max: number) => (Number.isFinite(input) ? Math.max(0, Math.min(max, Math.round(input as number))) : fallback);
  return { style, from: hexColor(value?.from), to: hexColor(value?.to), angle: clamp(value?.angle, 160, 360), grain: clamp(value?.grain, 0, 100), vignette: clamp(value?.vignette, 0, 100), glow: clamp(value?.glow, 0, 100), live: normalizeLiveWallpaper(value?.live) };
}

/** The CSS background of the Workspace backdrop, or "" for a solid one (the plain canvas color shows). */
export function backdropBackground({ from, to, spots, ...backdrop }: PaintedBackdrop): string {
  if (backdrop.style === "solid") return "";
  if (backdrop.style === "linear") return `linear-gradient(${backdrop.angle}deg, ${from}, ${to})`;
  if (backdrop.style === "radial") return `radial-gradient(120% 95% at 50% 0%, ${to}, ${from} 72%)`;
  return [
    `radial-gradient(60% 55% at 12% 8%, ${to} 0%, transparent 70%)`,
    `radial-gradient(55% 50% at 90% 18%, ${spots[0]} 0%, transparent 68%)`,
    `radial-gradient(70% 60% at 55% 100%, ${spots[1]} 0%, transparent 72%)`,
    from,
  ].join(",");
}

/** The plain colors the backdrop goes through, glow included, for whatever has to stay readable on it. A solid one is all `canvas`. */
export function backdropColors(backdrop: PaintedBackdrop, canvas: string, accent: string): string[] {
  const { from, to, spots } = backdrop;
  const colors = backdrop.style === "solid" ? [canvas] : backdrop.style === "mesh" ? [from, to, ...spots] : [from, to];
  return backdrop.glow ? [...colors, ...colors.map((color) => toward(color, accent, backdrop.glow * 0.5))] : colors;
}

let grainTile = "";
/** A small tile of noise, drawn once: cheap to repeat, unlike an SVG turbulence filter. */
function grainImage(): string {
  if (grainTile || typeof document === "undefined") return grainTile;
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 128;
  const context = canvas.getContext("2d");
  if (!context) return "";
  const image = context.createImageData(128, 128);
  let seed = 7;
  for (let index = 0; index < image.data.length; index += 4) {
    seed = (seed * 1664525 + 1013904223) >>> 0;
    const value = (seed >>> 24) & 255;
    image.data[index] = image.data[index + 1] = image.data[index + 2] = value;
    image.data[index + 3] = 255;
  }
  context.putImageData(image, 0, 0);
  grainTile = `url("${canvas.toDataURL("image/png")}")`;
  return grainTile;
}

/** The decorative layers drawn over the backdrop: accent glow, vignette and film grain, each as a CSS background. */
export function backdropEffects(backdrop: Backdrop, accent: string): { glow: string; vignette: string; grain: string; grainOpacity: number } {
  return {
    glow: backdrop.glow ? `radial-gradient(55% 42% at 50% 0%, color-mix(in srgb, ${accent} ${Math.round(backdrop.glow * 0.5)}%, transparent), transparent 70%)` : "",
    vignette: backdrop.vignette ? `radial-gradient(ellipse at center, transparent 52%, rgba(0, 0, 0, ${(backdrop.vignette / 100 * 0.7).toFixed(2)}) 100%)` : "",
    grain: backdrop.grain ? grainImage() : "",
    grainOpacity: backdrop.grain / 100 * 0.2,
  };
}

export function normalizeAppearanceTheme(value: string | undefined): AppearanceTheme {
  return appearanceThemes.some((theme) => theme.value === value)
    ? value as AppearanceTheme
    : "lume";
}

export function normalizeAccentColor(value: string | undefined): string | undefined {
  const normalized = value?.trim();
  return normalized && /^#[0-9a-f]{6}$/i.test(normalized) ? normalized.toLowerCase() : undefined;
}

export function normalizeOpacity(value: number | undefined, fallback = 100): number {
  return Number.isFinite(value)
    ? Math.max(0, Math.min(100, Math.round(value as number)))
    : fallback;
}

export function colorWithOpacity(color: string | undefined, opacity: number): string | undefined {
  const normalized = normalizeAccentColor(color);
  if (!normalized) return undefined;
  const alpha = normalizeOpacity(opacity) / 100;
  const channels = [1, 3, 5].map((index) => Number.parseInt(normalized.slice(index, index + 2), 16));
  return `rgba(${channels.join(", ")}, ${alpha})`;
}

/** Text and icons over the accent: white where it reads, else nearly black in the accent's own hue. */
export const inkOnAccent = (accent: string) => (contrast(toRgb("#ffffff"), toRgb(accent)) >= 3 ? "#ffffff" : toward("#0a0c0e", accent, 8));

export function appearanceAttributes(preferences: Preferences) {
  const accent = normalizeAccentColor(preferences.accentColor);
  const surface = (dark: boolean) => basePigments(preferences, dark)?.surface ?? themeSurface(preferences, dark);
  const night = accent ? toward(surface(true), standingOut(accent, surface(true), 3.4), normalizeOpacity(preferences.accentOpacity)) : themeOf(preferences).accent;
  return {
    theme: normalizeAppearanceTheme(preferences.appearanceTheme),
    accent,
    // The accent also colors text and thin lines: one too close to the panels leans away from them, each mode its own way.
    accentCss: accent && colorWithOpacity(standingOut(accent, surface(true), 3.4), preferences.accentOpacity),
    accentStrongCss: accent && colorWithOpacity(standingOut(accent, surface(false), 4), preferences.accentOpacity),
    // By day the accent is always dark enough for white (themeTokens.css).
    baseCss: [appearanceBaseCss(preferences), `--lume-on-accent-dark:${inkOnAccent(night)}`, appearanceFontCss(preferences.uiFont, preferences.codeFont)].filter(Boolean).join(";"),
  };
}
