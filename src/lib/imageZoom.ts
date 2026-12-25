const MAX = 6;
/** How far past its size the image follows the fingers before it springs back. */
const MIN_WHILE_PINCHING = 0.8;
const DOUBLE_TAP = 2.5;
const DOUBLE_TAP_MS = 280;
const TAP_DISTANCE = 10;

type Point = { x: number; y: number };
const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

/**
 * Zooms the image inside `node` with two fingers or a double tap, and moves the zoomed image with one. `node` needs
 * `touch-action: none` and the image `transform-origin: 0 0`. A mouse is left alone, with its own clicks.
 * `onTap` runs for a single tap while the image has its own size.
 */
export function imageZoom(node: HTMLElement, options: { onTap: () => void }) {
  const fingers = new Map<number, Point>();
  let scale = 1;
  let offset: Point = { x: 0, y: 0 };
  /** The fingers and the image where the gesture, or its last change of fingers, began. */
  let from = { center: { x: 0, y: 0 }, distance: 1, scale: 1, offset: { x: 0, y: 0 } };
  let pressed: Point = { x: 0, y: 0 };
  let moved = false;
  let onImage = false;
  let lastTap = { time: 0, x: 0, y: 0 };
  let tapTimer: ReturnType<typeof setTimeout> | undefined;
  let touchedAt = -Infinity;

  const image = () => node.querySelector("img");
  /** Where the image is without the zoom. */
  const resting = (target: HTMLImageElement) => ({ left: target.offsetLeft, top: target.offsetTop, width: target.offsetWidth, height: target.offsetHeight });

  function show(settle = false) {
    const target = image();
    if (!target) return;
    target.style.transition = settle && !matchMedia("(prefers-reduced-motion: reduce)").matches ? "transform 180ms ease-out" : "none";
    target.style.transform = scale === 1 && !offset.x && !offset.y ? "" : `translate(${offset.x}px, ${offset.y}px) scale(${scale})`;
  }

  /** Keeps the image over the screen: no gap at a side it is larger than, centered on one it fits in. */
  function bounded(next: Point, size: number): Point {
    const target = image();
    if (!target) return next;
    const rest = resting(target);
    const axis = (value: number, start: number, length: number, room: number) => {
      const drawn = length * size;
      if (drawn <= room) return (room - drawn) / 2 - start;
      return clamp(value, room - drawn - start, -start);
    };
    if (size <= 1) return { x: 0, y: 0 };
    return { x: axis(next.x, rest.left, rest.width, node.clientWidth), y: axis(next.y, rest.top, rest.height, node.clientHeight) };
  }

  /** The offset that keeps what was under `before` under `after` when the size changes. */
  function anchored(before: Point, after: Point, size: number): Point {
    const target = image();
    if (!target) return from.offset;
    const box = node.getBoundingClientRect();
    const rest = resting(target);
    const along = (start: number, was: number, is: number, moved: number) => is - start - ((was - start - moved) * size) / from.scale;
    return {
      x: along(box.left + rest.left, before.x, after.x, from.offset.x),
      y: along(box.top + rest.top, before.y, after.y, from.offset.y),
    };
  }

  function grip() {
    const [first, second] = [...fingers.values()];
    if (!first) return { center: { x: 0, y: 0 }, distance: 1 };
    if (!second) return { center: first, distance: 1 };
    return { center: { x: (first.x + second.x) / 2, y: (first.y + second.y) / 2 }, distance: Math.max(1, Math.hypot(first.x - second.x, first.y - second.y)) };
  }
  const restart = () => { from = { ...grip(), scale, offset }; };

  function settle() {
    scale = clamp(scale, 1, MAX);
    offset = bounded(offset, scale);
    show(true);
  }

  function tap(event: PointerEvent) {
    const point = { x: event.clientX, y: event.clientY };
    const again = event.timeStamp - lastTap.time < DOUBLE_TAP_MS && Math.hypot(point.x - lastTap.x, point.y - lastTap.y) < 40;
    clearTimeout(tapTimer);
    if (again && onImage) {
      lastTap = { time: 0, x: 0, y: 0 };
      from = { center: point, distance: 1, scale, offset };
      const next = scale > 1 ? 1 : DOUBLE_TAP;
      offset = bounded(anchored(point, point, next), next);
      scale = next;
      show(true);
      return;
    }
    lastTap = { time: event.timeStamp, ...point };
    if (scale > 1) return;
    // Beside the image there is nothing to zoom into, so it closes without waiting for a second tap.
    if (onImage) tapTimer = setTimeout(() => options.onTap(), DOUBLE_TAP_MS);
    else options.onTap();
  }

  function down(event: PointerEvent) {
    if (event.pointerType !== "touch" || fingers.size >= 2 || (event.target as Element).closest("button")) return;
    clearTimeout(tapTimer);
    fingers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    node.setPointerCapture?.(event.pointerId);
    if (fingers.size === 1) {
      pressed = { x: event.clientX, y: event.clientY };
      moved = false;
      onImage = event.target === image();
    } else moved = true;
    restart();
  }

  function move(event: PointerEvent) {
    if (!fingers.has(event.pointerId)) return;
    fingers.set(event.pointerId, { x: event.clientX, y: event.clientY });
    if (!moved) {
      if (Math.hypot(event.clientX - pressed.x, event.clientY - pressed.y) < TAP_DISTANCE) return;
      moved = true;
      restart();
    }
    const now = grip();
    if (fingers.size === 2) {
      scale = clamp((from.scale * now.distance) / from.distance, MIN_WHILE_PINCHING, MAX);
      offset = anchored(from.center, now.center, scale);
    } else if (scale > 1) offset = bounded(anchored(from.center, now.center, scale), scale);
    else return;
    show();
  }

  function up(event: PointerEvent) {
    if (!fingers.delete(event.pointerId)) return;
    touchedAt = event.timeStamp;
    if (fingers.size) return restart();
    if (moved || event.type === "pointercancel") settle();
    else tap(event);
  }

  /** The click a browser makes out of a touch, which `tap` has already answered. */
  function click(event: MouseEvent) {
    if (event.timeStamp - touchedAt > 700 || (event.target as Element).closest("button")) return;
    event.stopImmediatePropagation();
    event.preventDefault();
  }

  node.addEventListener("pointerdown", down);
  node.addEventListener("pointermove", move);
  node.addEventListener("pointerup", up);
  node.addEventListener("pointercancel", up);
  node.addEventListener("click", click, true);
  // The full-size file can be larger on screen than the preview it replaces.
  node.addEventListener("load", settle, true);
  window.addEventListener("resize", settle);
  return {
    update(next: { onTap: () => void }) { options = next; },
    destroy() {
      clearTimeout(tapTimer);
      node.removeEventListener("pointerdown", down);
      node.removeEventListener("pointermove", move);
      node.removeEventListener("pointerup", up);
      node.removeEventListener("pointercancel", up);
      node.removeEventListener("click", click, true);
      node.removeEventListener("load", settle, true);
      window.removeEventListener("resize", settle);
    },
  };
}
