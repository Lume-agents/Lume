import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import test from "node:test";

const library = new URL("../src/lib/", import.meta.url).href;
registerHooks({
  resolve(specifier, context, nextResolve) {
    const path = specifier.startsWith("$lib/") ? new URL(specifier.slice(5), library).href
      : specifier.startsWith(".") && context.parentURL?.startsWith(library) ? new URL(specifier, context.parentURL).href : null;
    return nextResolve(path ? path + (/\.[jt]s$/.test(path) ? "" : ".ts") : specifier, context);
  },
});
const stored = new Map();
globalThis.localStorage = { getItem: (key) => stored.get(key) ?? null, setItem: (key, value) => stored.set(key, String(value)) };
const { accentChoices, appearanceAttributes, appearanceThemes, backdropColorIn, backdropColors, backdropPresets, clearestPanel, inkOnAccent, normalizeBackdrop, normalizePanelOpacity, normalizePanelStyle, paintedBackdrop, workspaceCanvas } = await import("../src/lib/appearance.ts");
const { activeLook, appearanceLooks, firstLook, firstPreferences, guideLooks, lookPatch, ownLook, plainLook, sameLook, savedLooks, saveLooks } = await import("../src/lib/appearanceLooks.ts");
const { contrast, toOklch, toRgb, toward } = await import("../src/lib/color.ts");

const start = { appearanceTheme: "lume", accentOpacity: 100, darkBase: "theme", lightBase: "theme", panelStyle: "glass", panelOpacity: 78, backdrop: normalizeBackdrop(undefined), uiFont: "default", codeFont: "default" };
const wear = (look, preferences = start) => ({ ...preferences, ...lookPatch(look, preferences) });
const reads = (one, other) => contrast(toRgb(one), toRgb(other));
const modes = [["dark", true], ["light", false]];
/** The tokens a look sets inline, as { name: value }. */
const tokens = (preferences) => Object.fromEntries(appearanceAttributes(preferences).baseCss.split(";").map((line) => line.split(/:(.*)/s).slice(0, 2)));
const hex = (css) => { const [red, green, blue] = css.match(/\d+(\.\d+)?/g).map(Number); return `#${[red, green, blue].map((channel) => channel.toString(16).padStart(2, "0")).join("")}`; };

test("every look reads well by night and by day", () => {
  for (const look of appearanceLooks) for (const [mode, dark] of modes) {
    const preferences = wear(look), css = tokens(preferences), painted = paintedBackdrop(preferences, dark);
    const seed = css[`--lume-ink-seed-${mode}`], shade = css[`--lume-ink-shade-${mode}`], surface = css[`--lume-surface-${mode}`];
    // As themeTokens.css mixes them, with its own shades for a base that has none (graphite).
    const inks = dark ? { strong: toward(seed, "#ffffff", 8), text: toward(seed, shade ?? "#8e9c94", 22), muted: toward(seed, shade ?? "#6d7f73", 47) } : { strong: toward(seed, "#000000", 12), text: toward(seed, shade, 26), muted: toward(seed, shade, 52) };
    for (const under of [...backdropColors({ ...painted, glow: 0 }, workspaceCanvas(preferences, dark).color, look.accent), surface, css[`--lume-sidebar-${mode}`], css[`--lume-raised-${mode}`]]) {
      assert.ok(reads(inks.strong, under) >= 7, `${look.id}, ${mode}: titles on ${under}`);
      assert.ok(reads(inks.text, under) >= 4.5, `${look.id}, ${mode}: text on ${under} ${reads(inks.text, under).toFixed(2)}`);
      assert.ok(reads(inks.muted, under) >= 3, `${look.id}, ${mode}: quiet text on ${under} ${reads(inks.muted, under).toFixed(2)}`);
    }
    const { accentCss, accentStrongCss } = appearanceAttributes(preferences), accent = hex(dark ? accentCss : accentStrongCss);
    assert.ok(reads(accent, surface) >= 3.3, `${look.id}, ${mode}: the accent on the panels`);
    assert.ok(reads(dark ? css["--lume-on-accent-dark"] : "#ffffff", accent) >= 3, `${look.id}, ${mode}: text over the accent`);
  }
});

test("a background color keeps its hue in the mode it was not made for", () => {
  for (const { from, to } of backdropPresets) for (const color of [from, to]) for (const [, dark] of modes) {
    const shown = backdropColorIn(color, dark), [, chroma, hue] = toOklch(toRgb(color)), [, shownChroma, shownHue] = toOklch(toRgb(shown));
    assert.equal(backdropColorIn(shown, dark), shown, "one that reads well stays as it is");
    if (chroma > 0.03 && shownChroma > 0.02) assert.ok(Math.abs(Math.atan2(Math.sin(hue - shownHue), Math.cos(hue - shownHue))) < 0.35, `${color} → ${shown}`);
  }
});

test("panels take their color from the background, or from the theme when it is plain", () => {
  const tinted = tokens({ ...start, darkBase: "backdrop", backdrop: normalizeBackdrop({ style: "linear", from: "#0a0d26", to: "#33205e" }) });
  const [red, green, blue] = toRgb(tinted["--lume-surface-dark"]);
  assert.ok(blue > red && blue > green, "violet panels over a violet background");
  assert.equal(tinted["--lume-surface-light"], undefined, "only in the mode that asks for it");
  assert.equal(tokens({ ...start, darkBase: "backdrop" })["--lume-surface-dark"], undefined);
});

test("text over the accent is white only where white reads", () => {
  for (const accent of [...accentChoices, ...appearanceThemes.map((theme) => theme.accent), "#ffffff", "#000000"]) assert.ok(reads(inkOnAccent(accent), accent) >= 3, accent);
  assert.equal(inkOnAccent("#9b82df"), "#ffffff");
  assert.notEqual(inkOnAccent("#ffc068"), "#ffffff");
});

test("panel options fall back to glass and stay in range", () => {
  assert.equal(normalizePanelStyle("floating"), "floating");
  assert.equal(normalizePanelStyle("paper"), "glass");
  assert.equal(normalizePanelStyle(undefined), "glass");
  assert.deepEqual([undefined, Number.NaN, 0, 61.4, 400].map(normalizePanelOpacity), [78, 78, clearestPanel, 61, 100]);
});

test("a chosen look is recognized until its colors or its scene change", () => {
  assert.equal(activeLook(start)?.id, plainLook.id, "nothing behind the chats is the plain look");
  for (const look of [...appearanceLooks, plainLook]) {
    const worn = wear(look, { ...start, accentColor: "#123456", workspaceDarkBackgroundColor: "#222222", backdrop: normalizeBackdrop({ style: "mesh", grain: 40, live: { scene: "pond", strength: 55, themed: false } }) });
    assert.equal(activeLook(worn)?.id, look.id);
    assert.equal(worn.backdrop.live.strength, 55, "how strong the picture is stays as the user left it");
    assert.equal(activeLook({ ...worn, panelStyle: "solid", panelOpacity: 50, backdrop: { ...worn.backdrop, live: { ...worn.backdrop.live, strength: 90, motion: false } } })?.id, look.id, "a matter of taste");
    assert.equal(activeLook({ ...worn, accentColor: "#fe0102" }), undefined);
  }
  const lume = wear(appearanceLooks[0]);
  assert.equal(activeLook({ ...lume, backdrop: { ...lume.backdrop, live: { ...lume.backdrop.live, scene: "pond" } } }), undefined);
});

test("the user's own looks are kept, the latest first and never twice", () => {
  assert.deepEqual(savedLooks(), []);
  const mine = Array.from({ length: 8 }, (_, index) => ownLook({ ...start, accentColor: `#10101${index}` }));
  assert.equal(saveLooks([mine[0], mine[1], { ...mine[0], panelOpacity: 50 }]).length, 2);
  assert.deepEqual(savedLooks().map(({ accentColor }) => accentColor), ["#101010", "#101011"]);
  assert.equal(saveLooks(mine).length, 6);
  assert.ok(sameLook(savedLooks()[3], mine[3]));
  for (const broken of ["{", "7", '[null, "x"]']) { stored.set("lume:own-looks:v1", broken); assert.deepEqual(savedLooks(), []); }
});

test("a new install and a reset start in the Lume look, with three others at hand", async () => {
  const { defaultPreferences } = await import("../src/lib/lume.ts");
  const first = firstPreferences(defaultPreferences);
  assert.equal(activeLook(first)?.id, "lume");
  // domain.rs starts a new install with the same values.
  const expected = JSON.parse(readFileSync(new URL("fixtures/first-look.json", import.meta.url), "utf8"));
  assert.deepEqual(Object.fromEntries(Object.keys(expected).map((name) => [name, first[name]])), expected);
  assert.equal(activeLook(defaultPreferences)?.id, plainLook.id, "what is missing in older settings stays plain");
  assert.equal(guideLooks[0], firstLook);
  assert.deepEqual(guideLooks.map(({ id }) => id), ["lume", "midnight", "campfire", "plain"]);
});
