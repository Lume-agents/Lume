// Browser test of the web app on an iPhone: it asks for the Home Screen before spending the pairing code, reads the QR
// code with the camera and says what to do without the Relay. Set LUME_TEST_BROWSER for Chromium.
import assert from "node:assert/strict";
import QRCode from "qrcode";
import { areaAboveKeyboard, isAppleMobile } from "../mobile/src/iphone.ts";
import { onMobilePage } from "./support/mobile-page.mjs";

const iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_6 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Mobile/15E148 Safari/604.1";
const mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Safari/605.1.15";
assert.equal(isAppleMobile({ userAgent: iphone, platform: "iPhone", maxTouchPoints: 5 }), true);
assert.equal(isAppleMobile({ userAgent: mac, platform: "MacIntel", maxTouchPoints: 5 }), true, "an iPad says it is a Mac");
assert.equal(isAppleMobile({ userAgent: mac, platform: "MacIntel", maxTouchPoints: 0 }), false);
assert.equal(isAppleMobile({ userAgent: "Mozilla/5.0 (Linux; Android 15; Pixel 9)", platform: "Linux armv8l", maxTouchPoints: 5 }), false);

assert.deepEqual(areaAboveKeyboard(844, { height: 508.4, offsetTop: 12.2, scale: 1 }), { top: 12, height: 508 });
assert.equal(areaAboveKeyboard(844, { height: 844, offsetTop: 0, scale: 1 }), null);
assert.equal(areaAboveKeyboard(844, { height: 760, offsetTop: 0, scale: 1 }), null, "Safari's own bars are no keyboard");
assert.equal(areaAboveKeyboard(844, { height: 422, offsetTop: 100, scale: 2 }), null, "a zoomed page is no keyboard");

const link = (relay) => `https://lume-agents.github.io/Lume/#gateway=http%3A%2F%2F192.168.1.50%3A43124${relay ? "&relay=https%3A%2F%2Frelay.example.com&room=0123456789abcdef" : ""}&code=one-time-code`;
const picture = (text) => QRCode.toDataURL(text, { width: 380, margin: 3, errorCorrectionLevel: "M" });
const pictures = { lume: await picture(link(true)), other: await picture("https://example.com") };

const harness = `<script>
  import { MobileClient } from "./client.svelte";
  import EntryScreen from "./EntryScreen.svelte";
  import QrScanner from "./QrScanner.svelte";
  import SettingsScreen from "./SettingsScreen.svelte";
  const client = new MobileClient();
  client.language = "pt-BR";
  client.phase = "empty";
  window.__asked = [];
  client.api = async (path) => { window.__asked.push(path); throw new Error("stop here"); };
  window.__client = client;
  let settings = $state(false);
  window.__settings = () => (settings = true);
</script>
<div class="mobile-app dark" class:iphone={client.onIphone} style="position: fixed; inset: 0">
  {#if settings}<SettingsScreen {client} onOpenAppearance={() => {}} />{:else}<EntryScreen {client} />{/if}
  {#if client.scannerOpen}<QrScanner {client} />{/if}
</div>`;

function phone(standalone) {
  return new Function(`
    Object.defineProperty(navigator, "userAgent", { get: () => ${JSON.stringify(iphone)} });
    Object.defineProperty(navigator, "standalone", { get: () => ${standalone} });
    const pictures = ${JSON.stringify(pictures)};
    window.__show = "other";
    window.__stopped = 0;
    // A camera that films the QR code a little crooked.
    navigator.mediaDevices.getUserMedia = async () => {
      if (window.__denied) throw new DOMException("denied", "NotAllowedError");
      const images = {};
      for (const [name, source] of Object.entries(pictures)) { images[name] = new Image(); images[name].src = source; await images[name].decode(); }
      const canvas = Object.assign(document.createElement("canvas"), { width: 1280, height: 720 });
      const context = canvas.getContext("2d");
      const draw = () => { context.fillStyle = "#777"; context.fillRect(0, 0, 1280, 720); context.save(); context.translate(640, 360); context.rotate(.12); context.drawImage(images[window.__show], -190, -190); context.restore(); };
      draw();
      const timer = setInterval(draw, 60);
      const stream = canvas.captureStream(15);
      for (const track of stream.getTracks()) { const stop = track.stop.bind(track); track.stop = () => { window.__stopped += 1; clearInterval(timer); stop(); }; }
      return stream;
    };
  `);
}
const says = (text) => `document.body.innerText.includes(${JSON.stringify(text)})`;
const press = (text) => `[...document.querySelectorAll("button")].find((button) => button.textContent.includes(${JSON.stringify(text)})).click()`;

const inSafari = onMobilePage({ name: "iphone-safari", harness, fixture: phone(false) }, async ({ evaluate, wait, delay, screenshot }) => {
  await evaluate(`window.__client.handlePairingUrl(${JSON.stringify(link(true))})`);
  await wait(says("coloque o Lume na Tela de Início"));
  await delay(1300);
  assert.deepEqual(await evaluate("window.__asked"), [], "the code is still good for the Home Screen app");
  assert.equal(await evaluate(says("Wi-Fi local + Relay")), false);
  await screenshot("guide");
  await evaluate(press("Usar no Safari mesmo assim"));
  await wait('window.__asked.includes("/api/v1/pair")');
  assert.equal(await evaluate(says("coloque o Lume na Tela de Início")), false);
});

const onHomeScreen = onMobilePage({ name: "iphone-home", harness, fixture: phone(true) }, async ({ evaluate, wait, screenshot }) => {
  assert.equal(await evaluate(says("coloque o Lume na Tela de Início")), false);
  // Without the camera it says where to allow it.
  await evaluate("window.__denied = true");
  await evaluate(press("Escanear QR Code"));
  await wait(says("sem acesso à câmera"));
  await evaluate(press("Voltar"));
  await wait("!window.__client.scannerOpen");
  await evaluate("window.__denied = false");
  // Another QR code is not taken for Lume's, and the camera goes on looking.
  await evaluate(press("Escanear QR Code"));
  await wait(says("não é um QR de pareamento"));
  await screenshot("scanner");
  await evaluate('window.__show = "lume"');
  await wait('window.__asked.includes("/api/v1/pair")');
  assert.equal(await evaluate("window.__client.scannerOpen"), false);
  await wait("window.__stopped === 1");
  assert.equal(await evaluate("window.__client.relayRoom"), "0123456789abcdef");
  // A code without the Relay cannot work from Safari, so nothing is sent.
  await evaluate("window.__asked.length = 0");
  await evaluate(`window.__client.handlePairingUrl(${JSON.stringify(link(false).replace("one-time", "second"))})`);
  await wait(says("No iPhone, o Lume se conecta pelo Relay"));
  assert.deepEqual(await evaluate("window.__asked"), []);
  // Smaller text would make Safari zoom into the field.
  assert.ok(await evaluate('Math.min(...[...document.querySelectorAll("input")].map((input) => parseFloat(getComputedStyle(input).fontSize))) >= 16'));
  await evaluate("window.__settings()");
  await wait(says("Ajustes"));
  assert.equal(await evaluate(says("Baixar o app")), false, "an APK is of no use there");
});

await Promise.all([inSafari, onHomeScreen]);
console.log("The web app on an iPhone passed.");
