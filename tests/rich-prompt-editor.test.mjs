import assert from "node:assert/strict";
import { test } from "node:test";
import {
  chipTokenText,
  extractFilePaths,
  extractMentionedChats,
  hydratePromptSegments,
  nextChatMentionMode,
  renderFileChipIconSvg,
  renderMiniAvatarSvg,
  serializeSegments,
  splitFileChipDisplay,
  tokenizeInlineMessageMentions,
} from "../src/lib/richPromptModel.ts";
import {
  COMPOSER_FEATURE_TIPS_STORAGE_KEY,
  hasSeenComposerTip,
  markComposerTipSeen,
  readSeenComposerTips,
} from "../src/lib/composerFeatureTips.ts";

function memoryStorage() {
  const map = new Map();
  return {
    getItem: (key) => map.get(key) ?? null,
    setItem: (key, value) => {
      map.set(key, String(value));
    },
  };
}

test("inline chip serialization, hydration and extraction work with default and custom triggers", () => {
  const chatChip = {
    kind: "chat",
    id: "chat-1",
    sessionId: "s-backend",
    name: "Backend API",
    seed: "seed-backend",
    handle: "Backend-API",
    agent: "claude_code",
    mode: "auto",
  };
  const fileChip = {
    kind: "file",
    id: "file-1",
    path: "src/lib/lume.ts",
    isDirectory: false,
  };

  assert.equal(chipTokenText(chatChip), "@Backend-API");
  assert.equal(chipTokenText(fileChip), "#src/lib/lume.ts");

  const serialized = serializeSegments([
    { type: "text", text: "Peça para " },
    { type: "chip", chip: chatChip },
    { type: "text", text: " revisar " },
    { type: "chip", chip: fileChip },
    { type: "text", text: " hoje." },
  ]);
  assert.equal(serialized, "Peça para @Backend-API revisar #src/lib/lume.ts hoje.");

  const hydrated = hydratePromptSegments(
    serialized,
    [{ kind: "chat", sessionId: "s-backend", name: "Backend API", seed: "seed-backend", handle: "Backend-API", agent: "claude_code", mode: "auto" }],
    [{ kind: "file", path: "src/lib/lume.ts", isDirectory: false }],
  );
  assert.equal(hydrated.length, 5);
  assert.equal(hydrated[1].type, "chip");
  assert.equal(hydrated[1].chip.kind, "chat");
  assert.equal(hydrated[3].type, "chip");
  assert.equal(hydrated[3].chip.kind, "file");

  assert.deepEqual(
    extractMentionedChats([chatChip, { ...chatChip, id: "chat-2" }, fileChip]).map((c) => c.sessionId),
    ["s-backend"],
  );
  assert.deepEqual(extractFilePaths([chatChip, fileChip, { ...fileChip, id: "file-2" }]), ["src/lib/lume.ts"]);
  assert.equal(nextChatMentionMode("auto"), "context");
  assert.equal(nextChatMentionMode("context"), "direct");
  assert.equal(nextChatMentionMode("direct"), "auto");

  // Custom swapped triggers serialize & hydrate cleanly.
  const swapped = { chats: "#", files: "@", commands: "!" };
  assert.equal(chipTokenText(chatChip, swapped), "#Backend-API");
  assert.equal(chipTokenText(fileChip, swapped), "@src/lib/lume.ts");
});

test("splitFileChipDisplay and SVG helpers render deterministic inline chip visuals", () => {
  assert.deepEqual(splitFileChipDisplay("src/lib/app.ts"), { dir: "src/lib/", name: "app.ts" });
  assert.deepEqual(splitFileChipDisplay("src/lib/"), { dir: "src/", name: "lib/" });
  assert.deepEqual(splitFileChipDisplay("README.md"), { dir: "", name: "README.md" });

  const svg = renderMiniAvatarSvg("backend-seed", 15);
  assert.ok(svg.startsWith('<svg class="inline-chip-avatar" width="15" height="15"'));
  assert.ok(svg.includes("</svg>"));

  assert.ok(renderFileChipIconSvg(false).includes("<svg"));
  assert.ok(renderFileChipIconSvg(true).includes("<svg"));
});

test("tokenizeInlineMessageMentions highlights known chats and file paths without touching hex colors or issue numbers", () => {
  const knownChats = [
    { sessionId: "s1", name: "Backend API", handle: "Backend-API", seed: "seed-1" },
  ];
  const tokens = tokenizeInlineMessageMentions(
    "Fala com @Backend-API sobre #src/app.css e @src/lib/lume.ts (cor #ff00aa, issue #42)",
    { chats: "@", files: "#", commands: "/" },
    knownChats,
  );

  const chatTokens = tokens.filter((t) => t.kind === "chat");
  const fileTokens = tokens.filter((t) => t.kind === "file");
  assert.equal(chatTokens.length, 1);
  assert.equal(chatTokens[0].sessionId, "s1");
  assert.deepEqual(fileTokens.map((t) => t.path), ["src/app.css", "src/lib/lume.ts"]);
});

test("composer feature tips track first-time visibility per feature in storage", () => {
  const storage = memoryStorage();
  assert.equal(hasSeenComposerTip("chats", storage), false);
  assert.equal(hasSeenComposerTip("files", storage), false);
  assert.equal(hasSeenComposerTip("commands", storage), false);

  markComposerTipSeen("chats", storage);
  assert.equal(hasSeenComposerTip("chats", storage), true);
  assert.equal(hasSeenComposerTip("files", storage), false);

  markComposerTipSeen("files", storage);
  const seen = readSeenComposerTips(storage);
  assert.deepEqual([...seen].sort(), ["chats", "files"]);

  // Corrupt storage falls back safely to empty set.
  storage.setItem(COMPOSER_FEATURE_TIPS_STORAGE_KEY, "{invalid-json");
  assert.equal(readSeenComposerTips(storage).size, 0);
});
