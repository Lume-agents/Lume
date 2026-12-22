import assert from "node:assert/strict";
import { effortTier, mixHex, normalizeMascot, trailCell } from "../src/lib/effortMood.ts";

// Known effort names act the same whatever agent lists them.
assert.equal(effortTier("minimal", ["minimal", "low", "medium", "high", "xhigh"]), 0);
assert.equal(effortTier("low"), 1);
assert.equal(effortTier("medium"), 2);
assert.equal(effortTier(""), 2, "the model default is the attentive middle");
assert.equal(effortTier("inherit"), 2);
assert.equal(effortTier("high"), 3);
assert.equal(effortTier("XHigh"), 4);
assert.equal(effortTier("max"), 5);
assert.equal(effortTier("ultra"), 6);
assert.equal(effortTier("ultracode"), 6, "Claude's ultracode is the top step");
// An unknown name follows its place on the slider.
assert.equal(effortTier("turbo", ["calm", "turbo"]), 5);
assert.equal(effortTier("calm", ["calm", "turbo"]), 0);
assert.equal(effortTier("solo", ["solo"]), 2);

assert.equal(normalizeMascot("classic"), "classic");
assert.equal(normalizeMascot(undefined), "new");
assert.equal(normalizeMascot("anything"), "new");

assert.equal(mixHex("#000000", "#ffffff", 0), "#000000");
assert.equal(mixHex("#000000", "#ffffff", 1), "#ffffff");
assert.equal(mixHex("#000", "#fff", 0.5), "#808080");

// The trail is dark ahead of the knob, full right behind it and sparse far from it.
assert.equal(trailCell(30, 1, 0.9, 0.5).lit, false);
assert.equal(trailCell(0, 0, 0, 0).lit, false, "nothing is lit at the lowest effort");
const litAt = (from, to) => {
  let lit = 0;
  for (let column = from; column < to; column++) for (let row = 0; row < 4; row++) if (trailCell(column, row, column / 39, 1).lit) lit++;
  return lit;
};
assert.ok(litAt(36, 40) > litAt(0, 4), "denser near the knob");
assert.equal(litAt(39, 40), 4, "the cells under the knob are all lit");

console.log("Effort mood passed.");
