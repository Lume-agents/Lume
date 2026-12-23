import test from "node:test";
import assert from "node:assert/strict";
import {
  buildExcerpt,
  buildPaletteItems,
  fuzzyScore,
  parsePaletteQuery,
  searchLiveSessionMessages,
} from "../src/lib/commandPalette.ts";

function makeSession(overrides = {}) {
  return {
    id: "sess-1",
    agent: "claude_code",
    agentLabel: "Claude Code",
    sessionName: "API Refactor",
    project: "lume",
    source: "cli",
    controlOrigin: "lume",
    status: "waiting_for_input",
    statusLabel: "Waiting",
    startedAt: "10:00",
    updatedAt: 1_700_000_000_000,
    workingDirectory: "/work/lume",
    permissionProfile: {
      mode: "workspace_write",
      label: "Workspace",
      approvalPolicy: "on-request",
      canRespondFromLume: true,
      availableActions: ["allow_once"],
    },
    results: [
      {
        id: "r1",
        response: "Updated Kubernetes deployment manifests and verified rolling restart.",
        createdAt: 1_700_000_000_500,
        files: [],
        tests: [],
      },
    ],
    activities: [
      {
        id: "a1",
        kind: "prompt",
        title: "Prompt",
        detail: "Please check the Kubernetes rolling restart settings.",
        status: "completed",
        createdAt: 1_700_000_000_100,
        files: [],
      },
    ],
    capabilities: {
      canPrompt: true,
      canApprove: false,
      canAnswerQuestion: false,
      canTerminate: true,
      canOpenSource: false,
      canReadResults: true,
      canAttachImages: false,
      canInterrupt: false,
      canTakeControl: false,
      canCompact: true,
      promptDeliveries: ["new_turn"],
    },
    workSummary: {},
    activityTotal: 1,
    ...overrides,
  };
}

test("parsePaletteQuery recognizes >, @, # and ? category prefixes", () => {
  assert.deepEqual(parsePaletteQuery("> automations", "all"), {
    category: "commands",
    term: "automations",
    forcedByPrefix: true,
  });
  assert.deepEqual(parsePaletteQuery("@ api", "all"), {
    category: "chats",
    term: "api",
    forcedByPrefix: true,
  });
  assert.deepEqual(parsePaletteQuery("# store.rs", "all"), {
    category: "files",
    term: "store.rs",
    forcedByPrefix: true,
  });
  assert.deepEqual(parsePaletteQuery("? kubernetes", "all"), {
    category: "messages",
    term: "kubernetes",
    forcedByPrefix: true,
  });
  assert.deepEqual(parsePaletteQuery("hello", "notes"), {
    category: "notes",
    term: "hello",
    forcedByPrefix: false,
  });
});

test("fuzzyScore prioritizes exact/prefix matches and ignores accents", () => {
  const exact = fuzzyScore("automacao", "Automação");
  const substring = fuzzyScore("automacao", "Abrir Automação agendada");
  const miss = fuzzyScore("kubernetes", "Automação");
  assert.ok(exact > substring);
  assert.ok(substring > 0);
  assert.equal(miss, 0);
});

test("searchLiveSessionMessages extracts prompts and responses with centered excerpts", () => {
  const sessions = [makeSession()];
  const hits = searchLiveSessionMessages(sessions, (s) => s.sessionName || s.project, "kubernetes");
  assert.equal(hits.length, 2);
  assert.equal(hits[0].role, "response");
  assert.match(hits[0].excerpt, /Kubernetes/);
  assert.equal(hits[1].role, "prompt");

  const longText = `${"a".repeat(120)} target-token ${"b".repeat(120)}`;
  const excerpt = buildExcerpt(longText, "target-token", 60);
  assert.ok(excerpt.includes("target-token"));
  assert.ok(excerpt.startsWith("…") && excerpt.endsWith("…"));
});

test("buildPaletteItems unifies chats, messages, notes, files, commands and remote PCs", () => {
  const localChat = makeSession({ id: "local-1", sessionName: "Billing API" });
  const remoteChat = makeSession({
    id: "remote-1",
    sessionName: "Build Server",
    remote: { computerId: "node-mac", computer: "Mac Studio", canPrompt: true, canInterrupt: true },
  });

  const { items } = buildPaletteItems({
    rawQuery: "billing",
    activeCategory: "all",
    sessions: [localChat, remoteChat],
    sessionNameOf: (s) => s.sessionName || s.project,
    statusLabelOf: (s) => s.statusLabel,
    archivedMessages: [],
    notes: [
      {
        id: "n1",
        nativeSessionId: "",
        title: "Billing checklist",
        body: "Verify webhooks",
        kind: "note",
        pinned: true,
        createdAt: 1,
        updatedAt: 2,
      },
    ],
    files: [
      { directory: "/work/lume", project: "lume", path: "src/billing.ts", isDirectory: false },
    ],
    commands: [
      { id: "open-settings", title: "Settings", icon: "settings", keywords: ["config"] },
    ],
    lanNodes: [{ nodeId: "node-mac", address: "192.168.1.5", port: 8443, identity: { algorithm: "ed25519", publicKey: "pk", fingerprint: "fp" }, certificateSha256: "sha", deviceId: "dev", pairedAt: 1 }],
    relayNodes: [],
    pt: true,
  });

  const categories = new Set(items.map((item) => item.category));
  assert.ok(categories.has("chats"));
  assert.ok(categories.has("notes"));
  assert.ok(categories.has("files"));
  assert.ok(!categories.has("commands"));

  // Prefix `>` scopes strictly to commands
  const cmdOnly = buildPaletteItems({
    rawQuery: "> config",
    activeCategory: "all",
    sessions: [localChat],
    sessionNameOf: (s) => s.sessionName || s.project,
    statusLabelOf: (s) => s.statusLabel,
    archivedMessages: [],
    notes: [],
    files: [],
    commands: [{ id: "open-settings", title: "Settings", icon: "settings", keywords: ["config"] }],
    lanNodes: [],
    relayNodes: [],
    pt: false,
  });
  assert.equal(cmdOnly.parsed.category, "commands");
  assert.equal(cmdOnly.items.length, 1);
  assert.equal(cmdOnly.items[0].command?.id, "open-settings");
});

test("commands of a large family only show when searched for", () => {
  const list = (rawQuery) => buildPaletteItems({
    rawQuery, activeCategory: "commands", sessions: [], sessionNameOf: () => "", statusLabelOf: () => "", archivedMessages: [], notes: [], files: [], lanNodes: [], relayNodes: [], pt: true,
    commands: [
      { id: "open-appearance", title: "Aparência", icon: "image", keywords: ["tema"] },
      { id: "look:midnight", title: "Visual: Meia-noite", icon: "image", keywords: ["Meia-noite", "tema"], searchOnly: true },
    ],
  }).items.map(({ command }) => command?.id);
  assert.deepEqual(list(""), ["open-appearance"]);
  assert.deepEqual(list("meia-noite"), ["look:midnight"]);
  assert.deepEqual(list("tema").sort(), ["look:midnight", "open-appearance"]);
});
