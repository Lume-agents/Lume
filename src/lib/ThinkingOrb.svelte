<script lang="ts">
  import { onMount } from "svelte";
  import type { ActivityThinkingState } from "$lib/activityPresentation";
  import { BOARD, CHANGE_SECONDS, dotBoard, hasLight } from "$lib/thinkingDots";

  let { state: activity = "breathing", size = 40, paused = false, label = "Thinking", onframe } = $props<{
    state?: ActivityThinkingState;
    size?: number;
    paused?: boolean;
    label?: string;
    /** Called with each picture, for what moves beside it: together they cost the window one redraw, not two. */
    onframe?: (seconds: number) => void;
  }>();

  /**
   * Ten pictures a second. Each one makes the whole window be put together again for as long as an agent works, and
   * lights that go on and off need no more.
   */
  const FRAME_MS = 100;
  /** The picture of someone who prefers no motion. */
  const STILL_SECONDS = 2;

  let canvas: HTMLCanvasElement;
  let shown: ActivityThinkingState | undefined, before: ActivityThinkingState | undefined;
  let changedAt = -Infinity;
  let sync: (() => void) | undefined;

  $effect(() => {
    if (activity !== shown) { before = shown; shown = activity; changedAt = performance.now(); }
    void paused; void size;
    sync?.();
  });

  onMount(() => {
    const context = canvas.getContext("2d");
    if (!context) return;
    const calmer = window.matchMedia("(prefers-reduced-motion: reduce)");
    let visible = true, timer = 0, frame = 0, picture: ImageData | null = null, light = [0, 0, 0], strong = light, colorAt = -Infinity, space = -1;

    /** The colors around the drawing, read again now and then because the look can change. */
    function readColors(now: number) {
      if (now - colorAt < 1000) return;
      colorAt = now;
      const style = getComputedStyle(canvas);
      [light, strong] = [style.color, style.outlineColor].map((color) => {
        context!.clearRect(0, 0, 1, 1);
        context!.fillStyle = color;
        context!.fillRect(0, 0, 1, 1);
        return [...context!.getImageData(0, 0, 1, 1).data.slice(0, 3)];
      });
    }

    function draw(now: number) {
      const ratio = window.devicePixelRatio || 1, cell = Math.max(2, Math.floor((size * ratio) / BOARD)), side = cell * BOARD;
      const around = (size - side / ratio) / 2;
      if (canvas.width !== side || around !== space) {
        // Whole pixels for each light, and the drawing centered in the space it was given.
        canvas.width = canvas.height = side; canvas.style.padding = `${around}px`;
        space = around; picture = null; colorAt = -Infinity;
      }
      readColors(now);
      picture ??= context!.createImageData(side, side);
      const seconds = calmer.matches ? STILL_SECONDS : now / 1000, state = shown ?? activity;
      const change = calmer.matches ? 1 : (now - changedAt) / 1000 / CHANGE_SECONDS;
      const lights = dotBoard(state, seconds, before ?? state, change), { data } = picture, gap = Math.max(1, Math.round(cell / 5));
      const radius = (cell - gap) / 2;
      for (let y = 0; y < side; y++) {
        for (let x = 0; x < side; x++) {
          const column = Math.floor(x / cell), row = Math.floor(y / cell), at = (y * side + x) * 4;
          // Small lights are square, as a circle of two pixels is; larger ones are round.
          const inside = cell < 5 ? Number(x % cell < cell - gap && y % cell < cell - gap)
            : Math.max(0, Math.min(1, radius + 0.5 - Math.hypot((x % cell) + 0.5 - radius, (y % cell) + 0.5 - radius)));
          const lit = lights[row * BOARD + column], peak = Math.max(0, lit - 0.8) * 2.5;
          for (let channel = 0; channel < 3; channel++) data[at + channel] = light[channel] + (strong[channel] - light[channel]) * peak;
          data[at + 3] = hasLight(column, row) ? inside * 255 * (0.1 + 0.9 * lit) : 0;
        }
      }
      context!.putImageData(picture, 0, 0);
      onframe?.(seconds);
    }

    const stop = () => { window.clearTimeout(timer); window.cancelAnimationFrame(frame); };
    function next(now: number) {
      draw(now);
      timer = window.setTimeout(() => { frame = window.requestAnimationFrame(next); }, FRAME_MS - 10);
    }
    sync = () => {
      stop();
      if (!paused && !calmer.matches && visible && !document.hidden) frame = window.requestAnimationFrame(next);
      else draw(performance.now());
    };
    const observer = new IntersectionObserver(([entry]) => { visible = entry.isIntersecting; sync?.(); });
    const again = () => sync?.();
    observer.observe(canvas);
    document.addEventListener("visibilitychange", again);
    calmer.addEventListener("change", again);
    draw(performance.now());

    return () => {
      stop();
      sync = undefined;
      observer.disconnect();
      document.removeEventListener("visibilitychange", again);
      calmer.removeEventListener("change", again);
    };
  });
</script>

<span class="orb-accessibility">{label}</span>
<canvas bind:this={canvas} aria-hidden="true" style:width={`${size}px`} style:height={`${size}px`}></canvas>

<style>
  /* The lights take the color of the text around them; the strongest go toward the outline's, which draws no line. */
  canvas { outline-color: var(--workspace-text, currentColor); }
  /* A layer of its own, so a new picture does not paint the text around it again. */
  canvas { display: block; flex: 0 0 auto; box-sizing: border-box; image-rendering: pixelated; will-change: transform; }
  .orb-accessibility { position: absolute; width: 1px; height: 1px; padding: 0; overflow: hidden; clip: rect(0, 0, 0, 0); white-space: nowrap; border: 0; }
</style>
