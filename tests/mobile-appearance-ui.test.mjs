// Browser test of the phone's look, in the real app: a look chosen on the phone is worn by its screens and stays after a
// restart, and "Same as the computer" brings the computer's, scene included. Set LUME_TEST_BROWSER for Chromium.
import assert from "node:assert/strict";
import { onMobilePage } from "./support/mobile-page.mjs";

const harness = `<script>
  import { MobileClient } from "./client.svelte";
  import App from "./App.svelte";
  MobileClient.prototype.start = async function () {
    window.__client = this;
    this.language = "pt-BR";
    const online = { status: "online", transport: "lan", label: "" };
    this.savedComputers = [{ id: "casa", name: "Casa" }];
    this.activeComputerId = "casa";
    this.token = "paired";
    this.computerStatuses = { casa: online };
    this.computerDevices = { casa: { id: "1", scopes: ["monitor", "prompt"] } };
    this.connection = { state: "online", label: "" };
    this.snapshot = { protocolVersion: 1, desktopVersion: "", generatedAt: Date.now(), features: [], sessions: [], workflowGroups: [], workflowHistory: [] };
    this.phase = "app";
  };
  MobileClient.prototype.command = async (command) => ({ ok: true, data: command.type === "get_desktop_appearance" ? structuredClone(window.__computer) : [] });
</script>
<App />`;

function fixture() {
  window.__computer = {
    appearanceTheme: "ocean", accentColor: "#ffc068", accentOpacity: 100, darkBase: "backdrop", lightBase: "backdrop", uiFont: "inter", codeFont: "default", darkMode: true, mascot: "classic",
    backdrop: { style: "linear", from: "#0b1d33", to: "#3d2a4a", angle: 180, glow: 30, grain: 0, vignette: 0, live: { scene: "coast", strength: 60, motion: true, themed: true, reactive: true, texture: "dots" } },
  };
}

await onMobilePage({ name: "appearance", harness, fixture }, async ({ call, evaluate, wait, delay, screenshot }) => {
  const app = "document.querySelector('.mobile-app')", scene = "document.querySelector('.mobile-app > .live-wallpaper canvas')";
  const button = (label, scope) => `[...document.querySelectorAll(${JSON.stringify(`${scope} button`)})].find((item) => (item.getAttribute("aria-label") ?? item.textContent).replace(/\\s+/g, " ").trim().startsWith(${JSON.stringify(label)}))`;
  const press = async (label, scope = ".mobile-app") => { await wait(`Boolean(${button(label, scope)})`); await evaluate(`${button(label, scope)}.click()`); };
  const color = (name) => evaluate(`getComputedStyle(${app}).getPropertyValue(${JSON.stringify(name)}).trim()`);
  const kept = (field) => evaluate(`JSON.parse(localStorage.getItem("lume-mobile-appearance-v1") ?? "{}").${field}`);
  const drawn = () => evaluate(`(() => { const c = ${scene}, { data } = c.getContext("2d").getImageData(0, 0, c.width, c.height); let sum = 0; for (let i = 3; i < data.length; i += 4) sum += data[i] > 0; return sum; })()`);

  // Plain at first: no scene, and nothing painted behind the screens.
  assert.equal(await evaluate(scene), null);
  assert.equal(await evaluate(`${app}.classList.contains("scenic")`), false);

  // The settings open with the look in use; its page offers the same sections as the computer, without the panels.
  await press("Ajustes", "nav");
  await wait("document.querySelector('.look-hero')");
  await evaluate("document.querySelector('.look-hero [data-settings-page], .look-hero button').click()");
  await wait("document.querySelector('.appearance-screen .ap-look')");
  assert.deepEqual(await evaluate("[...document.querySelectorAll('.ap-tabs button')].map((tab) => tab.textContent.trim())"), ["Visual", "Cenário", "Cores", "Texto", "Mascote"]);

  // Choosing a look changes the whole phone at once, and it is saved.
  await press("Meia-noite", ".ap-looks");
  await wait(scene);
  assert.equal(await evaluate(`${app}.classList.contains("scenic")`), true);
  assert.deepEqual([await kept("accentColor"), await kept("darkBase"), await kept("backdrop.live.scene"), await kept("mode")], ["#a79bff", "backdrop", "skyline", "dark"]);
  assert.match(await color("--mobile-paint"), /gradient\(/);
  await wait(`(() => { const c = ${scene}; return c.width > 0; })()`);
  await delay(600);
  assert.ok((await drawn()) > 1000, "the scene is drawn behind the options");
  await screenshot("midnight");

  // The mascot chosen here is the one on the phone.
  await press("Mascote", ".ap-tabs");
  await press("Clássico", ".ap-mascots");
  await wait(`JSON.parse(localStorage.getItem("lume-mobile-appearance-v1")).mascot === "classic"`);

  // Nothing is wider than the screen, in any section.
  for (const tab of ["Visual", "Cenário", "Cores", "Texto", "Mascote"]) {
    await press(tab, ".ap-tabs");
    await delay(120);
    const wide = await evaluate("[...document.querySelectorAll('.appearance-screen .scroll *')].filter((item) => item.getBoundingClientRect().right > innerWidth + 1 && !item.closest('svg, canvas, .ap-swatches, .ap-tabs')).map((item) => item.className?.baseVal ?? item.className).slice(0, 5)");
    assert.deepEqual(wide, [], tab);
  }

  // The computer's look takes over, with its scene; the phone's own waits for its turn.
  await press("Igual ao computador", ".appearance-screen");
  await wait("window.__client.look.backdrop?.live?.scene === 'coast' && !document.querySelector('.ap-tabs')");
  assert.equal(await evaluate(`${app}.dataset.appearance`), "ocean");
  assert.equal(await kept("backdrop.live.scene"), "skyline");
  await delay(500);
  await screenshot("computer");
  await press("Igual ao computador", ".appearance-screen");
  await wait("window.__client.look.backdrop?.live?.scene === 'skyline' && document.querySelector('.ap-tabs')");

  // Behind a chat, or any other screen that covers it, the scene rests.
  await press("Voltar", ".appearance-screen");
  await wait("!document.querySelector('.appearance-screen')");
  await screenshot("settings");

  // After a restart it looks the same from the start.
  await call("Page.reload");
  await wait("window.__client && document.querySelector('.mobile-app.scenic > .live-wallpaper canvas')");
  assert.deepEqual([await evaluate("window.__client.look.accentColor"), await evaluate("window.__client.look.mascot")], ["#a79bff", "classic"]);
});
console.log("Phone appearance browser checks passed (looks, scene, mascot, same as the computer, restart).");
