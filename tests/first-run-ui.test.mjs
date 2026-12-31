// Browser test of the first time Lume opens: the guide, where a look can be chosen and is worn at once, and the choice between
// the Orb and the Workspace. Set LUME_TEST_BROWSER for Chromium; LUME_KEEP_SCREENSHOTS=1 keeps the pictures.
import assert from "node:assert/strict";
import { onPage } from "./support/page.mjs";

// Stands in for the Orb: it keeps the preferences and has its colors.
const harness = `<script>
  import { appearanceAttributes } from "$lib/appearance";
  import LiveWallpaper from "$lib/LiveWallpaper.svelte";
  import LiveWallpaperPicker from "$lib/LiveWallpaperPicker.svelte";
  import { firstPreferences } from "$lib/appearanceLooks";
  import { defaultPreferences } from "$lib/lume";
  import OnboardingGuide from "$lib/OnboardingGuide.svelte";
  import StartupModeChooser from "$lib/StartupModeChooser.svelte";
  const wallpapers = { Picture: LiveWallpaper, Scenes: LiveWallpaperPicker };
  const agent = (kind, label, change) => ({ kind, label, installed: true, configured: false, canConfigure: true, canLaunch: true, directPermissions: true, detail: "", ...change });
  let preferences = $state({ ...structuredClone(defaultPreferences), language: "pt-BR", darkMode: true, accentColor: "#3366cc" });
  let integrations = $state([agent("claude", "Claude Code"), agent("codex", "Codex")]);
  let page = $state("guide");
  const calls = [];
  const look = $derived(appearanceAttributes(preferences));
  const dark = $derived(preferences.darkMode ?? false);
  window.__first = { calls, get preferences() { return $state.snapshot(preferences); }, wear: (patch) => { preferences = { ...preferences, ...patch }; }, first: firstPreferences(defaultPreferences) };
</script>
<main class:dark style={look.baseCss} style:--orb-accent={dark ? look.accentCss : look.accentStrongCss} style:--orb-panel={dark ? "#1d2b26" : "#eef3ee"} style:--orb-ink={dark ? "#dde7e1" : "#23302a"}>
  {#if page === "guide"}
    <OnboardingGuide {preferences} {dark} {wallpapers} {integrations} plans={[]} onPatch={(patch) => { preferences = { ...preferences, ...patch }; }} onInstall={() => {}} onTest={() => {}} onDisconnect={() => {}}
      onConnect={({ kind }) => { calls.push(["connect", kind]); integrations = integrations.map((item) => (item.kind === kind ? { ...item, configured: true } : item)); }}
      onFinish={() => { calls.push(["finish"]); page = "chooser"; }} />
  {:else}
    <StartupModeChooser {preferences} {dark} {wallpapers} onChoose={async (mode, remember) => { calls.push(["open", mode, remember]); await new Promise((resolve) => setTimeout(resolve, 150)); }} />
  {/if}
</main>
<style>main { position: relative; width: 392px; height: 540px; color: var(--orb-ink); background: var(--orb-panel); }</style>`;

await onPage({
  name: "first-run", ready: "document.querySelector('.onboarding canvas')", viewport: { width: 392, height: 540, deviceScaleFactor: 2 },
  entry: 'import "./src/app.css"; import { mount } from "svelte"; import Harness from "./src/lib/FirstRunHarness.svelte"; mount(Harness, { target: document.getElementById("app") });',
  components: { "src/lib/FirstRunHarness.svelte": harness }, define: { "import.meta.env": '{"DEV":true}' },
}, async ({ evaluate, wait, delay, screenshot }) => {
  const title = () => evaluate("document.querySelector('#onboarding-title').textContent.trim()");
  const next = async (expected) => { await evaluate("document.querySelector('.onboarding footer .primary').click()"); await wait(`document.querySelector('#onboarding-title').textContent.trim() === ${JSON.stringify(expected)}`); };
  const preference = (field) => evaluate(`window.__first.preferences.${field}`);
  const card = (name) => `[...document.querySelectorAll('.look')].find((item) => item.textContent.trim() === ${JSON.stringify(name)})`;
  const calls = () => evaluate("window.__first.calls");

  // It opens with Lume at its desk, drawn in the user's colors although no scene is chosen.
  assert.equal(await title(), "Boas-vindas ao Lume");
  assert.equal(await evaluate("document.querySelector('.art [data-scene]').dataset.scene"), "studio");
  assert.equal(await preference("backdrop.live.scene"), "none");
  // A new install is already in the Lume look, and its card says so.
  const own = await evaluate("window.__first.preferences");
  await evaluate("window.__first.wear({ ...window.__first.first, language: 'pt-BR', darkMode: true })");
  await next("Escolha um visual");
  assert.equal(await evaluate("document.querySelector('.look.on').textContent.trim()"), "Lume");
  await delay(400);
  await screenshot("new-install");
  await evaluate("document.querySelector('.onboarding footer .quiet').click()");
  await wait("document.querySelector('#onboarding-title').textContent.trim() === 'Boas-vindas ao Lume'");
  await evaluate(`window.__first.wear({ accentColor: undefined, ...${JSON.stringify(own)} })`);
  await delay(300);
  await screenshot("welcome");

  // A few looks to choose from. Choosing one is seen at once, and the user's own mix is kept for later.
  await next("Escolha um visual");
  await wait("document.querySelectorAll('.look canvas').length === 3");
  assert.deepEqual(await evaluate("[...document.querySelectorAll('.look')].map((item) => item.textContent.trim())"), ["Lume", "Meia-noite", "Fogueira", "Liso"]);
  assert.equal(await evaluate("[...document.querySelectorAll('.onboarding .body')].every((item) => item.scrollHeight <= item.clientHeight + 1)"), true, "all of them fit");
  assert.equal(await evaluate("document.querySelector('.look.on')"), null, "an accent of their own is no ready look");
  await evaluate(`${card("Meia-noite")}.click()`);
  await wait(`${card("Meia-noite")}.getAttribute('aria-pressed') === 'true'`);
  assert.deepEqual([await preference("accentColor"), await preference("backdrop.live.scene"), await preference("panelStyle")], ["#a79bff", "skyline", "floating"]);
  assert.deepEqual(await evaluate("JSON.parse(localStorage.getItem('lume:own-looks:v1')).map((look) => look.accentColor)"), ["#3366cc"]);
  await evaluate(`${card("Fogueira")}.click()`);
  await wait(`${card("Fogueira")}.getAttribute('aria-pressed') === 'true'`);
  assert.equal(await evaluate("JSON.parse(localStorage.getItem('lume:own-looks:v1')).length"), 1, "a ready look is not one of their own");
  await evaluate("[...document.querySelectorAll('.modes button')].find((button) => button.textContent.trim() === 'Claro').click()");
  await wait("document.querySelector('.modes [aria-checked=true]').textContent.trim() === 'Claro'");
  assert.equal(await preference("darkMode"), false);
  await delay(300);
  await screenshot("looks");

  // Back and forth keeps everything; the agents say what to do next.
  await evaluate("document.querySelector('.onboarding footer .quiet').click()");
  await wait("document.querySelector('#onboarding-title').textContent.trim() === 'Boas-vindas ao Lume'");
  assert.equal(await evaluate("document.querySelector('.art [data-scene]').dataset.scene"), "camp", "the scene chosen is the one shown now");
  await next("Escolha um visual");
  await next("Configure seus agentes");
  assert.deepEqual(await evaluate("[...document.querySelectorAll('.agent-actions .named')].map((button) => button.textContent.trim())"), ["Conectar", "Conectar"]);
  await evaluate("document.querySelector('.agent-actions .named').click()");
  await wait("document.querySelectorAll('.agent-card.step-connected').length === 1");
  assert.equal(await evaluate("[...document.querySelectorAll('.agent-card')].every((item) => item.scrollWidth <= item.clientWidth + 1)"), true, "nothing is cut");
  await screenshot("agents");
  await next("GitHub CLI");
  await next("Tudo pronto");
  assert.match(await evaluate("document.querySelector('.lead').textContent"), /1 agente conectado\./);
  assert.match(await evaluate("document.querySelector('.points').textContent"), /Digite # para arquivos, @ para outros chats e \/ para comandos/);
  assert.equal(await evaluate("[...document.querySelectorAll('.points li')].at(-1).getBoundingClientRect().bottom <= document.querySelector('.onboarding footer').getBoundingClientRect().top"), true, "every point fits without scrolling");
  await screenshot("ready");
  await evaluate("document.querySelector('.onboarding footer .primary').click()");

  // Then the Orb or the Workspace, each in the look just chosen.
  await wait("document.querySelector('.startup-mode-chooser')");
  assert.deepEqual(await calls(), [["connect", await evaluate("window.__first.calls[0][1]")], ["finish"]]);
  assert.deepEqual(await evaluate("[...document.querySelectorAll('.mode-preview [data-scene]')].map((item) => item.dataset.scene)"), ["camp", "camp"]);
  await delay(200);
  await screenshot("chooser");
  await evaluate("document.querySelector('.remember-choice input').click()");
  await evaluate("document.querySelectorAll('.mode-option')[1].click()");
  await wait("document.querySelector('.mode-option.chosen')?.textContent.includes('Abrindo…')");
  await evaluate("document.querySelectorAll('.mode-option')[0].click()");
  await wait("!document.querySelector('.mode-option.chosen')");
  assert.deepEqual((await calls()).at(-1), ["open", "workspace", true]);
  assert.equal((await calls()).length, 3, "one choice at a time");
});
console.log("First run browser checks passed (guide, looks, agents, Orb or Workspace).");
