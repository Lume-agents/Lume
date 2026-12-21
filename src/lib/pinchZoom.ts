/**
 * A Lume window never zooms with a pinch: the interface size is a setting, not a gesture. Only the workflow
 * canvas zooms, and it receives the touchpad pinch as `touchpadPinchEvent`.
 *
 * - Linux (WebKitGTK) zooms the page in its own widget, so the backend stops the pinch there and sends it here.
 * - Windows (WebView2) turns a touchpad pinch into a wheel event with Ctrl, which the canvas already zooms with.
 * - macOS (WKWebView) sends Safari's gesture events.
 */
export const touchpadPinchEvent = "lume:touchpad-pinch";

/** `scale` is relative to where the pinch began: 1 at the start, 2 when the fingers are twice as far apart. */
export type TouchpadPinch = { phase: "begin" | "update" | "end"; scale: number };

export function blockPageZoom(target: Window = window) {
  const wheel = (event: WheelEvent) => { if (event.ctrlKey) event.preventDefault(); };
  const gesture = (event: Event) => event.preventDefault();
  const gestures = ["gesturestart", "gesturechange", "gestureend"];
  target.addEventListener("wheel", wheel, { passive: false });
  for (const name of gestures) target.addEventListener(name, gesture, { passive: false });
  return () => {
    target.removeEventListener("wheel", wheel);
    for (const name of gestures) target.removeEventListener(name, gesture);
  };
}
