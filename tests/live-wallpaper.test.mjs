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
const { appearanceThemes, backdropColors, backdropPresets, darkBases, lightBases, normalizeBackdrop, paintedBackdrop } = await import("../src/lib/appearance.ts");
const { calmMap } = await import("../src/lib/liveWallpaper/calm.ts");
const { blend, CALM_LEVELS, CELLS, contrast, coverage, READABLE, wallpaperPalette, wallpaperTiles } = await import("../src/lib/liveWallpaper/palette.ts");
const { DISSOLVE, WallpaperPlayer } = await import("../src/lib/liveWallpaper/player.ts");
const { wallpaperScenes } = await import("../src/lib/liveWallpaper/catalog.ts");
const { defaultLiveWallpaper, normalizeLiveWallpaper, wallpaperSceneIds } = await import("../src/lib/liveWallpaper/settings.ts");
const { ACCENT, cellOf, INK, MASCOT, Surface } = await import("../src/lib/liveWallpaper/surface.ts");

const factories = new Map(await Promise.all(wallpaperScenes.map(async ({ id, load }) => [id, (await load()).default])));
const rgb = (hex) => [1, 3, 5].map((index) => Number.parseInt(hex.slice(index, index + 2), 16));
const working = { busy: 1, asking: 0, agents: 3, minutes: 1427 }, quiet = { busy: 0, asking: 0, agents: 0, minutes: 75 }, waiting = { busy: 0.4, asking: 1, agents: 1, minutes: 600 };

/** Paints a scene the way the player does: the still picture once, then the moving layer over a copy of it. */
function stage(factory, setup) {
  const scene = factory(setup), still = new Surface(setup.cols, setup.rows);
  scene.still(still);
  const live = new Surface(setup.cols, setup.rows, still);
  return (time, mood) => { live.reset(); scene.live(live, time, mood); return live.cells.slice(); };
}
const changes = (before, after) => before.reduce((count, cell, index) => count + (cell === after[index] ? 0 : 1), 0);

test("the settings, the preferences type and the app agree on the scenes", () => {
  assert.deepEqual(wallpaperScenes.map(({ id }) => id), wallpaperSceneIds);
  const rust = readFileSync(new URL("../src-tauri/src/domain.rs", import.meta.url), "utf8").match(/LIVE_WALLPAPER_SCENES[^=]*=\s*\[([^\]]*)\]/)[1];
  assert.deepEqual([...rust.matchAll(/"([a-z]+)"/g)].map(([, id]) => id), wallpaperSceneIds);
  for (const { label, labelPt, hint, hintPt } of wallpaperScenes) assert.ok(label && labelPt && hint && hintPt);
});

test("saved wallpapers are kept in range and anything unknown turns them off", () => {
  assert.deepEqual(normalizeLiveWallpaper(undefined), defaultLiveWallpaper);
  assert.equal(defaultLiveWallpaper.scene, "none");
  assert.deepEqual(normalizeLiveWallpaper({ scene: "beach", strength: 400, texture: "hexagons", motion: "yes" }), { ...defaultLiveWallpaper, strength: 100 });
  assert.deepEqual(normalizeLiveWallpaper({ scene: "pond", strength: 3, texture: "pixels", motion: false, themed: false, reactive: false }), { scene: "pond", strength: 20, texture: "pixels", motion: false, themed: false, reactive: false });
  assert.deepEqual(normalizeBackdrop({ style: "mesh" }).live, defaultLiveWallpaper, "backdrops saved before live wallpapers");
});

for (const { id } of wallpaperScenes) {
  test(`${id}: draws at any size and depends only on the time and the agents`, () => {
    for (const [cols, rows] of [[236, 150], [107, 118], [64, 120], [300, 84], [24, 16]]) {
      for (const dark of [true, false]) {
        const setup = { cols, rows, dark, mascot: dark ? "new" : "classic" }, one = stage(factories.get(id), setup), other = stage(factories.get(id), setup);
        const first = [one(52, working), one(52.4, quiet), one(31, waiting)];
        // The same moments in another order: nothing may be left over from what was drawn before.
        const again = [31, 52.4, 52].map((time, index) => other(time, [waiting, quiet, working][index])).reverse();
        assert.deepEqual(first, again, `${cols}x${rows}`);
        for (const cells of first) assert.ok(cells.every((cell) => cell < CELLS));
        assert.ok(first[0].some(Boolean), "an empty picture");
      }
    }
  });

  test(`${id}: moves, but only a little`, () => {
    for (const mood of [working, quiet]) {
      const draw = stage(factories.get(id), { cols: 236, rows: 150, dark: true, mascot: "new" });
      let previous = draw(40, mood), total = 0;
      const steps = 60;
      for (let step = 1; step <= steps; step += 1) { const next = draw(40 + step / 6, mood); total += changes(previous, next); previous = next; }
      const share = total / steps / previous.length;
      assert.ok(share > 0, "it stands still");
      assert.ok(share < 0.03, `${(share * 100).toFixed(1)}% of the picture changes at every step`);
    }
  });
}

test("a panel over the left never hides who lives in the scene", () => {
  for (const id of ["coast", "orbit", "ridge"]) for (const side of [0, 44, 70]) {
    const cols = 236, draw = stage(factories.get(id), { cols, rows: 134, dark: true, mascot: "new", side });
    for (const mood of [working, quiet]) {
      const cells = draw(52, mood), seen = [...cells.keys()].filter((index) => cells[index] >= cellOf(MASCOT, 1) && cells[index] < cellOf(MASCOT, 1) + 8).map((index) => index % cols);
      assert.ok(seen.length > 20, `${id}: the mascot is there`);
      assert.ok(Math.min(...seen) >= side, `${id}: column ${Math.min(...seen)} is under a panel of ${side}`);
    }
  }
});

test("text stays readable on the brightest dot, whatever the theme", () => {
  const surfaces = [
    ...appearanceThemes.flatMap((theme) => [[theme.darkSurface, "#f5f8f5", true], [theme.lightSurface, "#121a15", false]]),
    ...darkBases.filter((base) => base.pigments).map(({ pigments }) => [pigments.surface, pigments.ink, true]),
    ...lightBases.filter((base) => base.pigments).map(({ pigments }) => [pigments.surface, pigments.ink, false]),
  ];
  const styles = [{ style: "solid" }, { style: "solid", glow: 100 }, { style: "mesh" }, ...backdropPresets.map(({ from, to }) => ({ style: "linear", from, to }))];
  let checked = 0;
  for (const [surface, ink, dark] of surfaces) for (const style of styles) for (const { accent } of [...appearanceThemes, { accent: "#ffffff" }, { accent: "#000000" }]) {
    const painted = paintedBackdrop({ backdrop: style, accentColor: accent, workspaceDarkBackgroundColor: surface, workspaceLightBackgroundColor: surface }, dark);
    const backdrop = backdropColors(painted, surface, accent).map(rgb), text = rgb(ink);
    const palette = wallpaperPalette({ dark, ink: text, accent: rgb(accent), backdrop, mono: false, mascot: "new", strength: 1 });
    for (let cell = 1; cell < CELLS; cell += 1) {
      const alpha = palette.alphas[CALM_LEVELS - 1][cell];
      for (const under of backdrop) {
        const wanted = Math.min(READABLE, contrast(text, under) * 0.62), got = contrast(text, blend(under, palette.colors[cell], alpha));
        assert.ok(got >= wanted - 0.05, `${ink} on ${under} with ${accent}, cell ${cell}: ${got.toFixed(2)} < ${wanted.toFixed(2)}`);
        checked += 1;
      }
      for (let level = 1; level < CALM_LEVELS; level += 1) assert.ok(palette.alphas[level][cell] <= palette.alphas[level - 1][cell], "every level is calmer than the one before");
    }
  }
  assert.ok(checked > 10000);
});

test("the picture is drawn in the theme's colors, or all in ink", () => {
  const theme = { dark: true, ink: [240, 243, 248], accent: [210, 174, 65], backdrop: [[4, 18, 28]], mono: false, mascot: "new", strength: 0.7 };
  const colored = wallpaperPalette(theme), mono = wallpaperPalette({ ...theme, mono: true }), strong = wallpaperPalette({ ...theme, strength: 1 });
  assert.deepEqual(colored.colors[cellOf(ACCENT, 5)], theme.accent);
  assert.deepEqual(colored.colors[cellOf(INK, 5)], theme.ink);
  assert.deepEqual(mono.colors[cellOf(ACCENT, 5)], theme.ink);
  assert.deepEqual(mono.colors[cellOf(MASCOT, 3)], colored.colors[cellOf(MASCOT, 3)], "the mascot keeps its own colors");
  assert.ok(strong.alphas[0][cellOf(INK, 5)] > colored.alphas[0][cellOf(INK, 5)]);
  assert.ok(colored.alphas[0][cellOf(INK, 8)] > colored.alphas[0][cellOf(INK, 1)]);
});

test("dots are round, pixels are square and the mascot fills its cells", () => {
  const dot = cellOf(INK, 8), size = 9;
  assert.equal(coverage(dot, size, 4, 4, "dots"), 1);
  assert.equal(coverage(dot, size, 0, 0, "dots"), 0);
  assert.equal(coverage(dot, size, 0, 0, "pixels"), 1);
  assert.equal(coverage(dot, size, 8, 8, "pixels"), 0, "a gap between the pixels");
  assert.equal(coverage(cellOf(MASCOT, 2), size, 0, 0, "dots"), 1);
  assert.equal(coverage(0, size, 4, 4, "dots"), 0);
  assert.ok(coverage(dot, 1, 0, 0, "dots") > 0, "cells too small for a dot are filled");
});

test("the picture steps back only around the text", () => {
  const cols = 120, map = calmMap(cols, 80, [{ left: 40, top: 30, right: 80, bottom: 60 }]), at = (x, y) => map[y * cols + x];
  for (let y = 30; y < 60; y += 1) for (let x = 40; x < 80; x += 1) assert.equal(at(x, y), CALM_LEVELS - 1);
  assert.equal(at(0, 0), 0);
  assert.equal(at(100, 45), 0);
  const ring = [];
  for (let y = 30; y < 60; y += 1) ring.push(at(83, y));
  assert.ok(ring.every((level) => level < CALM_LEVELS - 1) && ring.some(Boolean), "it fades around the text");
  assert.ok(calmMap(30, 20, [{ left: -50, top: -50, right: 200, bottom: 200 }]).every((level) => level === CALM_LEVELS - 1), "text wider than the picture");
});

/** A canvas that only remembers what was put on it. */
function canvas() {
  const puts = [];
  return { puts, createImageData: (width, height) => ({ width, height, data: new Uint8ClampedArray(width * height * 4) }), putImageData: (image, _x, _y, left, top, width, height) => puts.push({ image, left, top, width, height }) };
}
const theme = { dark: true, ink: [240, 243, 248], accent: [210, 174, 65], backdrop: [[4, 18, 28]], mono: false, mascot: "new", strength: 0.7 };
/** Two moving points on an otherwise still picture. */
const points = (cols) => () => ({ still: (surface) => surface.rect(0, 0, cols, 2, cellOf(INK, 3)), live: (surface, time) => { surface.set(5 + Math.floor(time), 10, cellOf(ACCENT, 8)); } });

test("the player only touches what changed", () => {
  const context = canvas(), player = new WallpaperPlayer(context), size = 4, factory = points(40);
  player.resize(40, 20, size, 0, false);
  player.show(factory, theme, "dots", 0, false);
  assert.equal(player.draw(0, quiet, 1), 81);
  assert.equal(player.draw(0.5, quiet, 1.2), 0);
  assert.equal(context.puts.length, 1, "nothing changed, nothing drawn");
  assert.equal(player.draw(1, quiet, 1.4), 2);
  assert.deepEqual({ ...context.puts[1], image: null }, { image: null, left: 5 * size, top: 10 * size, width: 2 * size, height: size });
  // The dot has the theme's color in the middle of its cell, and the cell it left is empty.
  const { data } = context.puts[1].image, pixel = (x, y) => [...data.subarray((y * 40 * size + x) * 4, (y * 40 * size + x) * 4 + 4)];
  const tiles = wallpaperTiles(wallpaperPalette(theme), size, "dots"), from = (cellOf(ACCENT, 8) * size * size + size + 1) * 4;
  assert.deepEqual(pixel(6 * size + 1, 10 * size + 1), [...tiles.subarray(from, from + 4)]);
  assert.deepEqual(pixel(5 * size + 1, 10 * size + 1), [0, 0, 0, 0]);
});

test("a new picture dissolves in, new colors apply at once", () => {
  const context = canvas(), player = new WallpaperPlayer(context);
  player.resize(40, 20, 4, 0);
  player.show(points(40), theme, "dots", 10);
  const early = player.draw(0, quiet, 10 + DISSOLVE * 0.3), rest = player.draw(0, quiet, 10 + DISSOLVE);
  assert.ok(early < 81 && rest > 0 && early + rest === 81);
  assert.equal(player.dissolving(10 + DISSOLVE / 2), true);
  assert.equal(player.dissolving(10 + DISSOLVE), false);
  const before = context.puts.at(-1).image.data.slice(), factory = points(40);
  player.show(factory, theme, "dots", 20);
  player.draw(0, quiet, 30);
  player.show(factory, { ...theme, accent: [80, 160, 220] }, "dots", 40);
  player.draw(0, quiet, 40);
  assert.notDeepEqual([...context.puts.at(-1).image.data], [...before]);
  player.show(null, theme, "dots", 50, false);
  player.draw(0, quiet, 51);
  assert.ok(context.puts.at(-1).image.data.every((value) => value === 0), "without a scene the canvas is empty");
});

test("text calms the picture under it, and the mascot steps back as a whole", () => {
  const context = canvas(), player = new WallpaperPlayer(context), size = 4;
  const factory = () => ({ still: (surface) => { surface.rect(0, 0, 40, 20, cellOf(INK, 8)); surface.rect(18, 4, 6, 6, cellOf(MASCOT, 4)); }, live: () => undefined });
  player.resize(40, 20, size, 0, false);
  player.show(factory, theme, "pixels", 0, false);
  player.draw(0, quiet, 1);
  const alpha = (x, y) => context.puts.at(-1).image.data[(y * size * 40 * size + x * size) * 4 + 3];
  const open = [alpha(2, 15), alpha(38, 15), alpha(18, 5)];
  assert.equal(open[0], open[1]);
  player.setCalm(calmMap(40, 20, [{ left: 0, top: 0, right: 20, bottom: 20 }]), 1, false);
  player.draw(0, quiet, 2);
  assert.ok(alpha(2, 15) < open[0], "calmer under the text");
  assert.equal(alpha(38, 15), open[1], "untouched far from it");
  assert.ok(alpha(18, 5) < open[2]);
  assert.equal(alpha(18, 5), alpha(23, 5), "one character, one opacity");
});

test("a resized window keeps the picture until the new one is in", () => {
  const context = canvas(), player = new WallpaperPlayer(context), factory = points(40);
  player.resize(40, 20, 4, 0, false);
  player.show(factory, theme, "dots", 0, false);
  player.draw(0, quiet, 1);
  player.resize(50, 24, 4, 2);
  player.draw(0, quiet, 2);
  // The picture is kept from the bottom left: the bar at its top is now four rows further down.
  const data = context.puts.at(-1).image.data, center = (x, y) => data[((y * 4 + 1) * 50 * 4 + x * 4 + 1) * 4 + 3];
  assert.ok(center(3, 4) > 0);
  player.draw(0, quiet, 2 + DISSOLVE);
  assert.equal(center(3, 4), 0);
  assert.ok(center(3, 0) > 0);
});
