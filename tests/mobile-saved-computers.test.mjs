import assert from "node:assert/strict";
import test from "node:test";
import {
  computeComputerId,
  defaultComputerName,
  formatLastConnected,
  isPermanentAuthError,
  shouldIgnoreLaunchPairingCode,
  transportKind,
  upsertSavedComputer,
} from "../mobile/src/savedComputers.ts";

test("computeComputerId prioritizes desktopId, then relayRoom, then gateway, then deviceId", () => {
  assert.equal(
    computeComputerId({ desktopId: "desk-1", relayRoom: "room-1", gateway: "http://192.168.1.5:43124", deviceId: "dev-1" }),
    "desktop:desk-1",
  );
  assert.equal(
    computeComputerId({ desktopId: null, relayRoom: "room-1", gateway: "http://192.168.1.5:43124", deviceId: "dev-1" }),
    "room:room-1",
  );
  assert.equal(
    computeComputerId({ desktopId: null, relayRoom: null, gateway: "http://192.168.1.5:43124/", deviceId: "dev-1" }),
    "gw:http://192.168.1.5:43124",
  );
  assert.equal(
    computeComputerId({ desktopId: null, relayRoom: null, gateway: "", deviceId: "dev-1" }),
    "dev:dev-1",
  );
});

test("upsertSavedComputer deduplicates re-pairings and preserves user custom names", () => {
  const initial = upsertSavedComputer([], {
    id: "desktop:abc",
    name: "PC do Escritório",
    gateway: "http://192.168.1.10:43124",
    desktopId: "abc",
    deviceId: "dev-old",
    relayUrl: "https://relay.lumeagents.dev",
    relayRoom: "room-abc",
    lastConnectedAt: 1_000,
    revoked: true,
    nativeStored: true,
  });

  const updated = upsertSavedComputer(initial, {
    id: "room:room-abc",
    name: "Meu computador",
    gateway: "",
    desktopId: null,
    deviceId: "dev-new",
    relayUrl: "https://relay.lumeagents.dev",
    relayRoom: "room-abc",
    lastConnectedAt: 2_000,
    revoked: false,
    token: "should-not-leak-when-native",
    nativeStored: true,
  });

  assert.equal(updated.length, 1);
  assert.equal(updated[0].id, "desktop:abc");
  assert.equal(updated[0].name, "PC do Escritório");
  assert.equal(updated[0].deviceId, "dev-new");
  assert.equal(updated[0].gateway, "http://192.168.1.10:43124");
  assert.equal(updated[0].revoked, false);
  assert.equal(updated[0].token, undefined);
});

test("isPermanentAuthError never wipes credentials on transient 401 or clock skew", () => {
  assert.equal(isPermanentAuthError(401, "expired_request"), false);
  assert.equal(isPermanentAuthError(401, "expired_auth"), false);
  assert.equal(isPermanentAuthError(401, "replayed_auth"), false);
  assert.equal(isPermanentAuthError(401, "relay_unauthorized"), false);
  assert.equal(isPermanentAuthError(401, undefined), false);
  assert.equal(isPermanentAuthError(403, "scope_required"), false);

  assert.equal(isPermanentAuthError(401, "invalid_device"), true);
  assert.equal(isPermanentAuthError(401, "invalid_token"), true);
  assert.equal(isPermanentAuthError(401, "unauthorized"), true);
  assert.equal(isPermanentAuthError(undefined, "device_revoked"), true);
});

test("shouldIgnoreLaunchPairingCode blocks stale Android launch intents without blocking fresh scans", () => {
  assert.equal(
    shouldIgnoreLaunchPairingCode({ code: "used-1", consumedCodes: ["used-1"], alreadyPaired: false, isColdLaunch: false }),
    true,
  );
  assert.equal(
    shouldIgnoreLaunchPairingCode({ code: "stale-cold", consumedCodes: [], alreadyPaired: true, isColdLaunch: true }),
    true,
  );
  assert.equal(
    shouldIgnoreLaunchPairingCode({ code: "fresh-warm", consumedCodes: ["used-1"], alreadyPaired: true, isColdLaunch: false }),
    false,
  );
  assert.equal(
    shouldIgnoreLaunchPairingCode({ code: "fresh-cold", consumedCodes: [], alreadyPaired: false, isColdLaunch: true }),
    false,
  );
});

test("defaultComputerName, transportKind and formatLastConnected produce friendly labels", () => {
  assert.equal(defaultComputerName({ desktopName: "workstation", gateway: "http://10.0.0.2:43124", language: "pt-BR" }), "workstation");
  assert.equal(defaultComputerName({ gateway: "http://192.168.1.50:43124", language: "pt-BR" }), "PC (192.168.1.50)");
  assert.equal(defaultComputerName({ relayRoom: "abcdef123456", language: "pt-BR" }), "Computador ABCDEF");
  assert.equal(transportKind({ gateway: "http://192.168.1.50:43124", relayUrl: "https://r.dev", relayRoom: "room" }), "both");
  assert.equal(transportKind({ gateway: "", relayUrl: "https://r.dev", relayRoom: "room" }), "relay");
  assert.equal(transportKind({ gateway: "http://192.168.1.50:43124", relayUrl: null, relayRoom: null }), "lan");
  assert.equal(formatLastConnected(100_000, "pt-BR", 120_000), "Conectado agora há pouco");
  assert.equal(formatLastConnected(100_000, "pt-BR", 100_000 + 5 * 60_000), "Último acesso há 5 min");
});
