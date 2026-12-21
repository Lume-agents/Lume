import test from "node:test";
import assert from "node:assert/strict";
import { openPaneAlongside } from "../src/lib/workspacePaneLayout.ts";

test("openPaneAlongside opens target chat beside the current pane without replacing it", () => {
  assert.deepEqual(openPaneAlongside(["a"], "b", "a"), ["a", "b"]);
  assert.deepEqual(openPaneAlongside(["a", "c"], "b", "a"), ["a", "b", "c"]);
  assert.deepEqual(openPaneAlongside(["a", "c"], "b", "c"), ["a", "c", "b"]);
  assert.deepEqual(openPaneAlongside(["a", "b"], "b", "a"), ["a", "b"]);
  assert.deepEqual(openPaneAlongside([], "b", null), ["b"]);
});

test("openPaneAlongside preserves the source pane when 3 panes are already open", () => {
  assert.deepEqual(openPaneAlongside(["a", "c", "d"], "b", "a"), ["a", "b", "d"]);
  assert.deepEqual(openPaneAlongside(["a", "c", "d"], "b", "c"), ["a", "c", "b"]);
  assert.deepEqual(openPaneAlongside(["a", "c", "d"], "b", "d"), ["a", "b", "d"]);
});
