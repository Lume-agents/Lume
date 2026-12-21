import assert from "node:assert/strict";
import test from "node:test";
import {
  mergeMultiComputerSessions,
  normalizeMonitoredIds,
  resolveTargetSessionId,
  summarizeMultiConnection,
} from "../mobile/src/multiComputer.ts";

const saved = [
  { id: "desktop:work", name: "Work PC", gateway: "http://10.0.0.1:43124", desktopId: "work", deviceId: "d1", relayUrl: null, relayRoom: null, lastConnectedAt: 100, revoked: false },
  { id: "desktop:home", name: "Home PC", gateway: "http://10.0.0.2:43124", desktopId: "home", deviceId: "d2", relayUrl: null, relayRoom: null, lastConnectedAt: 90, revoked: false },
  { id: "desktop:revoked", name: "Old PC", gateway: "http://10.0.0.3:43124", desktopId: "old", deviceId: "d3", relayUrl: null, relayRoom: null, lastConnectedAt: 80, revoked: true },
];

test("normalizeMonitoredIds keeps active first, drops revoked, and deduplicates", () => {
  const result = normalizeMonitoredIds(
    ["desktop:home", "desktop:revoked", "desktop:work", "desktop:home", "unknown"],
    saved,
    "desktop:work",
  );
  assert.deepEqual(result, ["desktop:work", "desktop:home"]);
});

test("mergeMultiComputerSessions preserves unique raw IDs and disambiguates collisions", () => {
  const { sessions, routing } = mergeMultiComputerSessions([
    {
      computerId: "desktop:work",
      computerName: "Work PC",
      sessions: [
        { id: "unique-a", sessionName: "API" },
        { id: "shared-id", sessionName: "Work Shared" },
      ],
    },
    {
      computerId: "desktop:home",
      computerName: "Home PC",
      sessions: [
        { id: "unique-b", sessionName: "App" },
        { id: "shared-id", sessionName: "Home Shared" },
      ],
    },
  ]);

  assert.equal(sessions.length, 4);
  assert.equal(sessions[0].id, "unique-a");
  assert.equal(sessions[0].computerId, "desktop:work");
  assert.equal(sessions[0].computerName, "Work PC");
  assert.equal(sessions[0].rawSessionId, "unique-a");

  assert.equal(sessions[1].id, "desktop:work::shared-id");
  assert.equal(sessions[1].rawSessionId, "shared-id");
  assert.equal(sessions[3].id, "desktop:home::shared-id");
  assert.equal(sessions[3].rawSessionId, "shared-id");

  assert.deepEqual(routing.get("desktop:home::shared-id"), {
    computerId: "desktop:home",
    rawSessionId: "shared-id",
  });

  // Resolving notification target with computerId hits the exact disambiguated session.
  assert.equal(resolveTargetSessionId(sessions, "shared-id", "desktop:home"), "desktop:home::shared-id");
  assert.equal(resolveTargetSessionId(sessions, "shared-id", "desktop:work"), "desktop:work::shared-id");
  assert.equal(resolveTargetSessionId(sessions, "unique-b", null), "unique-b");
});

test("summarizeMultiConnection reports accurate single-PC and multi-PC connection pills", () => {
  assert.deepEqual(
    summarizeMultiConnection(
      [{ id: "a", name: "Work", status: "online", transport: "relay", label: "Conectado (Relay)", scopes: [], sessionCount: 1, activeCount: 1, attentionCount: 0 }],
      "pt-BR",
    ),
    { state: "online", label: "Conectado (Relay)" },
  );

  assert.deepEqual(
    summarizeMultiConnection(
      [
        { id: "a", name: "Work", status: "online", transport: "lan", label: "Conectado", scopes: [], sessionCount: 1, activeCount: 1, attentionCount: 0 },
        { id: "b", name: "Home", status: "online", transport: "relay", label: "Conectado (Relay)", scopes: [], sessionCount: 2, activeCount: 0, attentionCount: 1 },
      ],
      "pt-BR",
    ),
    { state: "online", label: "2 PCs" },
  );

  assert.deepEqual(
    summarizeMultiConnection(
      [
        { id: "a", name: "Work", status: "online", transport: "lan", label: "Conectado", scopes: [], sessionCount: 1, activeCount: 0, attentionCount: 0 },
        { id: "b", name: "Home", status: "connecting", transport: "relay", label: "Conectando…", scopes: [], sessionCount: 0, activeCount: 0, attentionCount: 0 },
      ],
      "pt-BR",
    ),
    { state: "online", label: "1/2 PCs" },
  );

  assert.deepEqual(
    summarizeMultiConnection(
      [
        { id: "a", name: "Work", status: "connecting", transport: null, label: "Conectando…", scopes: [], sessionCount: 0, activeCount: 0, attentionCount: 0 },
        { id: "b", name: "Home", status: "offline", transport: null, label: "Offline", scopes: [], sessionCount: 0, activeCount: 0, attentionCount: 0 },
      ],
      "pt-BR",
    ),
    { state: "connecting", label: "Conectando PCs…" },
  );
});
