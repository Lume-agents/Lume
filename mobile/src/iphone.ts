// What an iPhone or iPad needs from the web app. There it runs in Safari or from the Home Screen, not in a native shell.

type Browser = { userAgent: string; platform?: string; maxTouchPoints?: number };

/** An iPad says it is a Mac, but no Mac has a touch screen. */
export function isAppleMobile(browser: Browser): boolean {
  return /iPhone|iPad|iPod/i.test(browser.userAgent)
    || (/^Mac/i.test(browser.platform ?? "") && (browser.maxTouchPoints ?? 0) > 1);
}

/** Opened from its own icon. Its storage is not Safari's, so a pairing made in one does not exist in the other. */
export function isHomeScreenApp(): boolean {
  return Boolean((navigator as Navigator & { standalone?: boolean }).standalone)
    || matchMedia("(display-mode: standalone)").matches;
}

export type VisibleArea = { top: number; height: number };

/** The part of the screen the keyboard leaves free, or null while it is closed. Zooming also shrinks the viewport. */
export function areaAboveKeyboard(windowHeight: number, viewport: { height: number; offsetTop: number; scale: number }): VisibleArea | null {
  if (Math.abs(viewport.scale - 1) > 0.01 || windowHeight - viewport.height < 120) return null;
  return { top: Math.max(0, Math.round(viewport.offsetTop)), height: Math.round(viewport.height) };
}

/** Safari draws the keyboard over the page instead of resizing it. Returns how to stop. */
export function followKeyboard(change: (area: VisibleArea | null) => void): () => void {
  const viewport = window.visualViewport;
  if (!viewport) return () => {};
  const update = () => change(areaAboveKeyboard(window.innerHeight, viewport));
  viewport.addEventListener("resize", update);
  viewport.addEventListener("scroll", update);
  update();
  return () => {
    viewport.removeEventListener("resize", update);
    viewport.removeEventListener("scroll", update);
  };
}
