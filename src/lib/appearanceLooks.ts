import { normalizeBackdrop, type AppearanceTheme, type DarkBase } from "$lib/appearance";
import type { Backdrop, PanelStyle, Preferences } from "$lib/domain";

/** A complete look: a scene with its light, an accent that suits it and panels in the same colors. */
export interface AppearanceLook {
  id: string;
  label: string;
  labelPt: string;
  scene: Backdrop["live"]["scene"];
  /** The closest tint, for the windows that have no background of their own. */
  theme: AppearanceTheme;
  /** Without one, the tint's own. */
  accent?: string;
  paint: Pick<Backdrop, "style" | "from" | "to" | "angle" | "glow" | "vignette">;
  panels: PanelStyle;
  /** The color of the panels in the dark, for a look whose background would tint everything. */
  darkBase?: DarkBase;
}

/** Panels take their color from the background, where there is one and the look has none of its own. */
const baseOf = (look: AppearanceLook) => (look.paint.style === "solid" ? "theme" : "backdrop");
const radial = (from: string, to: string, glow = 0, vignette = 0) => ({ style: "radial" as const, from, to, angle: 180, glow, vignette });
const linear = (from: string, to: string, angle: number, glow = 0, vignette = 0) => ({ style: "linear" as const, from, to, angle, glow, vignette });

/** Chosen by hand for the dark; by day each background turns light by itself, keeping its hue. */
export const appearanceLooks: AppearanceLook[] = [
  { id: "lume", label: "Lume", labelPt: "Lume", scene: "studio", theme: "lume", accent: "#4cc38a", paint: radial("#0a0d0c", "#17241e"), panels: "glass", darkBase: "graphite" },
  { id: "midnight", label: "Midnight", labelPt: "Meia-noite", scene: "skyline", theme: "violet", accent: "#a79bff", paint: linear("#0a0d26", "#33205e", 165), panels: "floating" },
  { id: "highland", label: "Highland", labelPt: "Serra", scene: "ridge", theme: "ocean", accent: "#7cc4d6", paint: linear("#0b1a26", "#27465a", 175), panels: "glass" },
  { id: "beacon", label: "Beacon", labelPt: "Farol", scene: "coast", theme: "ocean", accent: "#ffc068", paint: radial("#04111f", "#10436b"), panels: "floating" },
  { id: "campfire", label: "Campfire", labelPt: "Fogueira", scene: "camp", theme: "ember", accent: "#ff9a55", paint: linear("#140c16", "#532616", 180), panels: "glass" },
  { id: "orbit", label: "Orbit", labelPt: "Órbita", scene: "orbit", theme: "violet", accent: "#c792ff", paint: radial("#07050f", "#331a63"), panels: "floating" },
  { id: "koi", label: "Koi", labelPt: "Carpas", scene: "pond", theme: "ocean", accent: "#ff8a6b", paint: linear("#031a1f", "#0c4c4f", 150), panels: "glass" },
  { id: "aurora", label: "Aurora", labelPt: "Aurora", scene: "aurora", theme: "lume", accent: "#6ff0c0", paint: linear("#0c1033", "#0d4a4a", 200), panels: "floating" },
  { id: "jungle", label: "Lost valley", labelPt: "Vale perdido", scene: "valley", theme: "forest", accent: "#bfe05f", paint: linear("#0c1608", "#31491c", 185), panels: "glass" },
  { id: "contours", label: "Sand", labelPt: "Areia", scene: "contours", theme: "ember", accent: "#e6c08c", paint: radial("#12100d", "#3a3127"), panels: "glass" },
];

/** Lume's own colors, with nothing behind them. */
export const plainLook: AppearanceLook = { id: "plain", label: "Plain", labelPt: "Liso", scene: "none", theme: "lume", paint: { style: "solid", from: undefined, to: undefined, angle: 160, glow: 0, vignette: 0 }, panels: "solid" };

/** What choosing a look changes. How strong the picture is, whether it moves, fonts and mascot stay as they are. */
export function lookPatch(look: AppearanceLook, preferences: Preferences): Partial<Preferences> {
  const backdrop = normalizeBackdrop(preferences.backdrop);
  return {
    appearanceTheme: look.theme, accentColor: look.accent, accentOpacity: 100, darkBase: look.darkBase ?? baseOf(look), lightBase: baseOf(look), panelStyle: look.panels,
    workspaceBackgroundColor: undefined, workspaceDarkBackgroundColor: undefined, workspaceLightBackgroundColor: undefined,
    backdrop: { ...backdrop, ...look.paint, grain: 0, live: { ...backdrop.live, scene: look.scene, themed: true } },
  };
}

/** The look of a new install, the same as `Preferences::first_run` in domain.rs. Whoever already has Lume keeps their own. */
export const firstLook = appearanceLooks[0];
/** The settings Lume starts with, to go back to them. */
export const firstPreferences = (defaults: Preferences): Preferences => ({ ...structuredClone(defaults), ...lookPatch(firstLook, defaults) });
/** The few the first run offers: the one it starts with and three that differ the most. The settings have them all. */
export const guideLooks: AppearanceLook[] = [firstLook, ...appearanceLooks.filter(({ id }) => id === "midnight" || id === "campfire"), plainLook];

/** Everything a look is made of, for the ones the user puts together. */
const lookKeys = ["appearanceTheme", "accentColor", "accentOpacity", "darkBase", "lightBase", "customDarkSurfaces", "customLightSurfaces", "backdrop", "panelStyle", "panelOpacity",
  "workspaceBackgroundColor", "workspaceBackgroundOpacity", "workspaceDarkBackgroundColor", "workspaceDarkBackgroundOpacity", "workspaceLightBackgroundColor", "workspaceLightBackgroundOpacity"] as const satisfies readonly (keyof Preferences)[];
export type OwnLook = Pick<Preferences, (typeof lookKeys)[number]>;

export const ownLook = (preferences: Preferences) =>
  ({ ...Object.fromEntries(lookKeys.map((key) => [key, preferences[key] ?? undefined])), backdrop: normalizeBackdrop(preferences.backdrop) }) as OwnLook;

/** Whether two looks have the same scene and colors. How solid the panels are and how much the picture shows is a matter of taste. */
export function sameLook(one: OwnLook, other: OwnLook): boolean {
  const [a, b] = [one, other].map(({ backdrop: { live, ...paint }, ...look }) => JSON.stringify([
    { ...look, panelStyle: null, panelOpacity: null, customDarkSurfaces: look.darkBase === "custom" && look.customDarkSurfaces, customLightSurfaces: look.lightBase === "custom" && look.customLightSurfaces },
    paint.style === "solid" ? [paint.glow, paint.grain, paint.vignette] : paint, live.scene, live.scene === "none" || live.themed,
  ]));
  return a === b;
}

/** The look in use: the one that would change nothing if it were chosen now. */
export const activeLook = (preferences: Preferences) =>
  [...appearanceLooks, plainLook].find((look) => sameLook(ownLook(preferences), ownLook({ ...preferences, ...lookPatch(look, preferences) })));

const storageKey = "lume:own-looks:v1", mostLooks = 6;
/** The looks the user kept on this computer, the latest first. */
export function savedLooks(): OwnLook[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(storageKey) ?? "[]");
    if (!Array.isArray(saved)) return [];
    return saved.filter((look) => look && typeof look === "object").slice(0, mostLooks).map((look) => ownLook(look as Preferences));
  } catch { return []; }
}
export function saveLooks(looks: OwnLook[]): OwnLook[] {
  const kept = looks.filter((look, index) => looks.findIndex((other) => sameLook(look, other)) === index).slice(0, mostLooks);
  try { localStorage.setItem(storageKey, JSON.stringify(kept)); } catch { /* They stay for this run when storage is unavailable. */ }
  return kept;
}
/** Called before a look is chosen: what the user had put together joins the looks they kept, so nothing is lost. */
export const keepOwnLook = (preferences: Preferences, kept = savedLooks()): OwnLook[] => (activeLook(preferences) ? kept : saveLooks([ownLook(preferences), ...kept]));
