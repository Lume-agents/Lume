import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import test from "node:test";

const library = new URL("../src/lib/", import.meta.url).href;
registerHooks({ resolve: (specifier, context, nextResolve) => nextResolve(specifier.startsWith("$lib/") ? `${new URL(specifier.slice(5), library).href}.ts` : specifier, context) });
const { findSettings, pageWords, settingsEntries } = await import("../src/lib/settingsIndex.ts");

const source = (name) => readFileSync(new URL(name, library), "utf8");
const items = [
  ...settingsEntries.map(({ page, tab, labelPt, words = "" }) => ({ page, tab, label: labelPt, words })),
  { page: "agents", label: "Agentes", words: pageWords.agents },
  { page: "companions", label: "Apps complementares", words: pageWords.companions },
  { page: "mobileAccess", label: "Acesso pelo celular", words: pageWords.mobileAccess },
];
const found = (query) => findSettings(items, query).map(({ label }) => label);

test("every setting the search offers is written on its page by that name", () => {
  const screens = readdirSync(new URL(library)).filter((name) => name.endsWith(".svelte")).map(source).join("\n");
  const missing = settingsEntries.filter(({ label, labelPt }) => !screens.includes(`"${label}", "${labelPt}"`)).map(({ label }) => label);
  assert.deepEqual(missing, []);
});

test("an appearance setting opens the section it is in", () => {
  const appearance = source("AppearanceSettings.svelte");
  const tabs = new Set([...appearance.matchAll(/\{ id: "(\w+)"[^}]*icon: "\w+"/g)].map(([, id]) => id));
  for (const { page, tab, label } of settingsEntries) {
    assert.equal(Boolean(tab), page === "appearance", label);
    if (tab) assert.ok(tabs.has(tab), `${label}: ${tab}`);
  }
});

test("settings are found by their name, by other names, without accents and by the start of a word", () => {
  assert.equal(found("cenario")[0], "Cenário");
  assert.equal(found("CENÁRIO")[0], "Cenário");
  assert.equal(found("wallpaper")[0], "Cenário");
  assert.equal(found("papel de par")[0], "Cenário");
  assert.deepEqual(found("fonte mono"), ["Código e terminal"]);
  assert.ok(found("escuro").includes("Modo"));
  assert.ok(found("celular").includes("Acesso pelo celular"));
});

test("a name comes before other names, and every word has to match", () => {
  // "Som" is in the name of one setting and among the words of others.
  const sounds = found("sons");
  assert.deepEqual(sounds.slice(0, 2).sort(), ["Sons sutis", "Volume dos sons"]);
  assert.deepEqual(found("volume sons"), ["Volume dos sons"]);
  assert.deepEqual(found("volume inexistente"), []);
  assert.deepEqual(found("  "), []);
  assert.deepEqual(found("enario"), [], "the middle of a word is not a match");
});
