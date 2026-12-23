// Opens a page with the phone app's real client and screens in Chromium, for the tests that need to see them.
import { onPage } from "./page.mjs";

/**
 * Runs `test` on a page made of `harness`, a Svelte component as if in mobile/src that leaves the client in
 * `window.__client`. `fixture` runs in the page before anything else. LUME_KEEP_SCREENSHOTS=1 keeps the screenshots.
 */
export function onMobilePage({ name, harness, fixture }, test) {
  return onPage({
    name: `mobile-${name}`, fixture, ready: "window.__client",
    entry: 'import "./src/lib/themeTokens.css"; import "./mobile/src/fonts.css"; import "./mobile/src/base.css"; import { mount } from "svelte"; import Harness from "./mobile/src/Harness.svelte"; mount(Harness, { target: document.getElementById("app") });',
    components: { "mobile/src/Harness.svelte": harness },
    define: { __LUME_MOBILE_VERSION__: '"0.0.0"' },
    viewport: { width: 390, height: 780, deviceScaleFactor: 2, mobile: true },
  }, async (page) => {
    await page.evaluate("window.__client.appearance = { ...window.__client.appearance, mode: 'dark' }");
    await test(page);
  });
}
