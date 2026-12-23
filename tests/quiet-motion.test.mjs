import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import test from "node:test";

const root = new URL("../", import.meta.url);
const files = ["src/lib/", "src/routes/", "src/"].flatMap((folder) => readdirSync(new URL(folder, root)).filter((name) => /\.(svelte|css)$/.test(name)).map((name) => folder + name));
/** What only turns while something loads or while the pointer is over it, or lives in a tour. */
const brief = /spin|shimmer|loading|config-pulse|token-pulse|usage-pulse|mcp-pulse|add-label-pulse|knob-pulse|tour-pulse|update-sweep|workspace-opening|role-icon|image-spin/;
const passing = new Set(["src/lib/TourDemo.svelte", "src/lib/StartupModeChooser.svelte", "src/lib/EffortMascot.svelte"]);

test("what moves for as long as an agent works moves in steps", () => {
  // Any smooth endless animation, even of a dot of 5 pixels, has WebKitGTK put the whole window together 60 times a
  // second: most of a processor core and a good part of the graphics card for as long as the agent works.
  const smooth = [];
  for (const file of files) {
    if (passing.has(file)) continue;
    for (const [, value] of readFileSync(new URL(file, root), "utf8").matchAll(/animation:\s*([^;}]*\binfinite\b[^;}]*)/g)) {
      for (const one of value.split(/,(?![^(]*\))/)) if (one.includes("infinite") && !one.includes("steps(") && !brief.test(one)) smooth.push(`${file}: ${one.trim()}`);
    }
  }
  assert.deepEqual(smooth, []);
});

test("the thinking animation draws a few pictures a second, not one for each of the screen", () => {
  const orb = readFileSync(new URL("src/lib/ThinkingOrb.svelte", root), "utf8");
  assert.ok(Number(orb.match(/FRAME_MS = (\d+)/)?.[1]) >= 80);
  assert.doesNotMatch(readFileSync(new URL("package.json", root), "utf8"), /thinking-orbs/);
});
