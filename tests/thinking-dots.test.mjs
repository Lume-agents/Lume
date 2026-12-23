import assert from "node:assert/strict";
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
const { BOARD, dotBoard, hasLight } = await import("../src/lib/thinkingDots.ts");
const { activityThinkingLabel } = await import("../src/lib/activityPresentation.ts");
const states = ["breathing", "working", "searching", "listening", "composing", "shaping", "solving", "weaving", "connecting"];
const lit = (board) => board.reduce((sum, light) => sum + light, 0);

test("every activity has a drawing of its own that keeps moving and never goes out", () => {
  const seen = new Set();
  for (const state of states) {
    assert.ok(activityThinkingLabel(state, "en"), state);
    const frames = Array.from({ length: 80 }, (_, index) => dotBoard(state, 100 + index / 10));
    for (const board of frames) {
      assert.equal(board.length, BOARD * BOARD);
      assert.ok(board.every((light) => light >= 0 && light <= 1), `${state} has a light out of range`);
      assert.ok(lit(board) > 1.5, `${state} goes dark`);
    }
    const steps = frames.slice(1).map((board, index) => board.some((light, place) => Math.abs(light - frames[index][place]) > 0.05));
    assert.ok(steps.filter(Boolean).length > steps.length * 0.45, `${state} stands still`);
    seen.add(frames[0].join());
  }
  assert.equal(seen.size, states.length);
});

test("the corners of the board have no lights", () => {
  for (const state of states) {
    const board = dotBoard(state, 3);
    board.forEach((light, place) => { if (!hasLight(place % BOARD, Math.floor(place / BOARD))) assert.equal(light, 0); });
  }
  assert.equal(hasLight(0, 0), false);
  assert.equal(hasLight(1, 1), true);
});

test("a drawing changes into another light by light", () => {
  const from = dotBoard("breathing", 5), to = dotBoard("working", 5);
  assert.deepEqual(dotBoard("working", 5, "breathing", 0.0001), from);
  assert.deepEqual(dotBoard("working", 5, "breathing", 1), to);
  let before = 0;
  for (const change of [0.25, 0.5, 0.75]) {
    const mixed = dotBoard("working", 5, "breathing", change);
    mixed.forEach((light, place) => assert.ok(light === from[place] || light === to[place]));
    const changed = mixed.filter((light, place) => light === to[place] && to[place] !== from[place]).length;
    assert.ok(changed > before, "fewer lights changed than before");
    before = changed;
  }
});
