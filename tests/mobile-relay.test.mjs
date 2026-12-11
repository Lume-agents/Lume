import assert from "node:assert/strict";
import crypto from "node:crypto";
import test from "node:test";
import {
  ed25519PublicKey,
  ed25519PublicKeyFallback,
  ed25519Sign,
  ed25519SignFallback,
} from "../mobile/src/ed25519.ts";
import {
  formatPairingFailure,
  isRelayConnectingError,
  isTransportNetworkError,
  parsePairingTarget,
  pairingIntentUrl,
} from "../mobile/src/pairing.ts";
import { ChunkReassembler, encodeWireFrames, isAllowedRelayUrl, relayWebsocketUrl } from "../mobile/src/relay.ts";
import { relayPairingSecret } from "../mobile/src/crypto.ts";

test("Ed25519 matches RFC 8032 test vectors and Node.js crypto verify", async () => {
  const seed = Buffer.from("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60", "hex");
  const expectedPub = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
  const expectedSig =
    "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155" +
    "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b";

  const pub = await ed25519PublicKey(seed);
  const sig = await ed25519Sign(new Uint8Array(0), seed, pub);
  assert.equal(Buffer.from(pub).toString("hex"), expectedPub);
  assert.equal(Buffer.from(sig).toString("hex"), expectedSig);

  // Also verify the BigInt fallback with dedicated pointDouble.
  const fallbackPub = await ed25519PublicKeyFallback(seed);
  const fallbackSig = await ed25519SignFallback(new Uint8Array(0), seed, fallbackPub);
  assert.equal(Buffer.from(fallbackPub).toString("hex"), expectedPub);
  assert.equal(Buffer.from(fallbackSig).toString("hex"), expectedSig);

  const challengeMsg = Buffer.from("LUME-RELAY-V1\nroom-abc\nnonce-xyz\nclient");
  const challengeSig = await ed25519Sign(challengeMsg, seed, pub);
  const spkiPrefix = Buffer.from("302a300506032b6570032100", "hex");
  const keyObj = crypto.createPublicKey({
    key: Buffer.concat([spkiPrefix, Buffer.from(pub)]),
    format: "der",
    type: "spki",
  });
  assert.equal(crypto.verify(null, challengeMsg, keyObj, challengeSig), true);
});

test("parsePairingTarget parses LAN+Relay and Relay-only links", () => {
  const both = parsePairingTarget(
    "https://lume-agents.github.io/Lume/#gateway=http%3A%2F%2F192.168.1.50%3A43124&relay=https%3A%2F%2Frelay.lumeagents.dev&room=0123456789abcdef&code=secret123",
  );
  assert.deepEqual(both, {
    gateway: "http://192.168.1.50:43124",
    code: "secret123",
    token: null,
    deviceId: null,
    desktopId: null,
    relayUrl: "https://relay.lumeagents.dev",
    relayRoom: "0123456789abcdef",
  });

  const relayOnly = parsePairingTarget(
    "https://lume-agents.github.io/Lume/#relay=https%3A%2F%2Frelay.lumeagents.dev&room=0123456789abcdef&code=secret456",
  );
  assert.equal(relayOnly?.gateway, "");
  assert.equal(relayOnly?.relayUrl, "https://relay.lumeagents.dev");
  assert.equal(relayOnly?.relayRoom, "0123456789abcdef");
  assert.equal(relayOnly?.code, "secret456");

  globalThis.location = { href: "https://lume-agents.github.io/Lume/" };
  const intent = pairingIntentUrl(both);
  assert.ok(intent.includes("relay=https%3A%2F%2Frelay.lumeagents.dev"));
  assert.ok(intent.includes("room=0123456789abcdef"));
});

test("relayWebsocketUrl, relayPairingSecret, and chunking round-trip cleanly", async () => {
  assert.equal(
    relayWebsocketUrl("https://relay.lumeagents.dev/", "room1"),
    "wss://relay.lumeagents.dev/v1/rooms/room1/connect",
  );
  assert.equal(
    relayWebsocketUrl("http://127.0.0.1:9000", "room1"),
    "ws://127.0.0.1:9000/v1/rooms/room1/connect",
  );
  const secret = await relayPairingSecret("abc");
  assert.equal(secret.length, 43);

  const bigMessage = "z".repeat(220_000);
  const frames = encodeWireFrames({ kind: "stream_error", code: "big", message: bigMessage });
  assert.equal(frames.length, 3);
  const reassembler = new ChunkReassembler();
  let joined = null;
  for (const frame of frames) {
    const parsed = JSON.parse(new TextDecoder().decode(frame));
    assert.equal(parsed.kind, "chunk");
    joined = reassembler.push(parsed.transferId, parsed.index, parsed.total, parsed.data);
  }
  assert.ok(joined);
  const decoded = JSON.parse(new TextDecoder().decode(joined));
  assert.equal(decoded.code, "big");
  assert.equal(decoded.message, bigMessage);

  // Insecure public Relay URLs must be rejected; loopback is allowed for tests.
  assert.equal(isAllowedRelayUrl("https://relay.lumeagents.dev"), true);
  assert.equal(isAllowedRelayUrl("http://127.0.0.1:8787"), true);
  assert.equal(isAllowedRelayUrl("http://relay.example.com"), false);
  assert.equal(isAllowedRelayUrl("ws://relay.example.com"), false);
  assert.throws(() => relayWebsocketUrl("http://relay.example.com", "room1"));
  const stripped = parsePairingTarget(
    "https://lume-agents.github.io/Lume/#relay=http%3A%2F%2Frelay.example.com&room=0123456789abcdef&code=secret",
  );
  assert.equal(stripped?.relayUrl, null);
  assert.equal(stripped?.relayRoom, null);
  assert.equal(
    parsePairingTarget("lume://pair?relay=http%3A%2F%2Frelay.example.com&room=0123456789abcdef&code=secret"),
    null,
  );

  // ChunkReassembler caps concurrent pending transfers.
  const capped = new ChunkReassembler();
  for (let i = 0; i < 4; i += 1) {
    assert.equal(capped.push(`t${i}`, 0, 2, "YQ"), null);
  }
  assert.equal(capped.push("t4", 0, 1, "YQ"), null);
});

test("isTransportNetworkError and formatPairingFailure distinguish Relay vs LAN errors", () => {
  assert.equal(isTransportNetworkError(new TypeError("Failed to fetch")), true);
  assert.equal(isTransportNetworkError(new Error("Network request failed")), true);
  assert.equal(isTransportNetworkError(new Error("net::ERR_ADDRESS_UNREACHABLE")), true);
  const aborted = new Error("signal is aborted without reason");
  aborted.name = "AbortError";
  assert.equal(isTransportNetworkError(aborted), true);

  const httpErr = Object.assign(new Error("Pairing code expired"), { status: 401 });
  assert.equal(isTransportNetworkError(httpErr), false);

  const relayNet = formatPairingFailure(new TypeError("Failed to fetch"), {
    hasRelay: true,
    platform: "android",
    language: "pt-BR",
  });
  assert.match(relayNet, /Relay/i);
  assert.doesNotMatch(relayNet, /rede local|mesmo Wi-Fi/i);

  const relayRejected = formatPairingFailure(new Error("Relay rejected connection (pairing_invalid)"), {
    hasRelay: true,
    platform: "android",
    language: "pt-BR",
  });
  assert.match(relayRejected, /Relay recusou/i);

  const expired = formatPairingFailure(new Error("O código de pareamento expirou"), {
    hasRelay: true,
    platform: "android",
    language: "pt-BR",
  });
  assert.match(expired, /expirou/i);

  const lanNet = formatPairingFailure(new TypeError("Failed to fetch"), {
    hasRelay: false,
    platform: "android",
    language: "pt-BR",
  });
  assert.match(lanNet, /rede local/i);
  assert.match(lanNet, /Relay/i);

  assert.equal(isRelayConnectingError(Object.assign(new Error("Still connecting via Relay…"), { code: "RELAY_CONNECTING" })), true);
  assert.equal(isRelayConnectingError(new Error("Relay is not connected yet.")), true);
  assert.equal(isRelayConnectingError(new Error("Unauthorized")), false);
});
