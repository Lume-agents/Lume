import assert from "node:assert/strict";
import { blockPageZoom } from "../src/lib/pinchZoom.ts";

const page = new EventTarget();
const cancelable = (type, extra = {}) => Object.assign(new Event(type, { cancelable: true }), extra);

// A pinch (a wheel with Ctrl on WebView2, a gesture on WKWebView) never zooms the window.
const stop = blockPageZoom(page);
const pinch = cancelable("wheel", { ctrlKey: true });
page.dispatchEvent(pinch);
assert.equal(pinch.defaultPrevented, true);
for (const type of ["gesturestart", "gesturechange", "gestureend"]) {
  const gesture = cancelable(type);
  page.dispatchEvent(gesture);
  assert.equal(gesture.defaultPrevented, true, type);
}

// An ordinary scroll still scrolls.
const scroll = cancelable("wheel", { ctrlKey: false });
page.dispatchEvent(scroll);
assert.equal(scroll.defaultPrevented, false);

stop();
const after = cancelable("wheel", { ctrlKey: true });
page.dispatchEvent(after);
assert.equal(after.defaultPrevented, false, "removing the guard lets the event through again");

console.log("pinch zoom test passed");
