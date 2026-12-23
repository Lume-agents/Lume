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
import { ChunkReassembler, encodeWireFrames, isAllowedRelayUrl, MobileRelayClient, relayWebsocketUrl } from "../mobile/src/relay.ts";
import { decodeBytes, decryptPayload, encodeBytes, encryptPayload, keyFromSecret, relayPairingSecret } from "../mobile/src/crypto.ts";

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

test("the Relay stream takes what changed, and starts over once when a message is lost", async () => {
  const key = await keyFromSecret("token");
  const auths = [], goodbyes = [];
  let relay;
  // The Relay and the computer behind it.
  class FakeSocket {
    static OPEN = 1;
    readyState = 1;
    constructor() {
      relay = this;
      setTimeout(() => this.deliver({ t: "challenge", nonce: "n" }));
    }
    deliver(frame) { this.onmessage({ data: JSON.stringify(frame) }); }
    async send(text) {
      const frame = JSON.parse(text);
      if (frame.t === "hello") return this.deliver({ t: "ready", nodeOnline: true });
      const wire = JSON.parse(new TextDecoder().decode(decodeBytes(frame.c)));
      if (wire.kind === "stream_auth") auths.push(await decryptPayload(key, wire, "lume-stream-auth-v1"));
      if (wire.kind === "stream_close") goodbyes.push(wire.streamNonce);
    }
    close() { this.readyState = 3; }
  }
  const original = globalThis.WebSocket;
  globalThis.WebSocket = FakeSocket;
  const until = async (ready) => {
    for (let attempt = 0; attempt < 200; attempt += 1) { if (ready()) return; await new Promise((resolve) => setTimeout(resolve, 5)); }
    assert.fail("timed out: " + ready);
  };
  const say = async (stream, sequence, message) => {
    const envelope = await encryptPayload(key, message, `lume-stream-message-v1:${stream}:${sequence}`);
    for (const frame of encodeWireFrames({ kind: "stream_message", sequence, ...envelope })) relay.deliver({ t: "msg", c: encodeBytes(frame) });
  };
  const patch = (base, ...ids) => ({
    type: "patch", events: [],
    patch: { base, fields: {}, sessionIds: ["one"], sessions: [{ id: "one", fields: {}, lists: { activities: { ids, items: [{ id: ids.at(-1) }] } } }] },
  });
  const snapshot = (...ids) => ({ type: "snapshot", sequence: 1, snapshot: { sessions: [{ id: "one", activities: ids.map((id) => ({ id })) }] } });

  const seen = [];
  const note = (value) => seen.push(value.sessions[0].activities.map((activity) => activity.id).join(" "));
  const errors = [];
  const client = new MobileRelayClient("https://relay.example.com", "room", crypto.randomBytes(32), "phone", key);
  try {
    await client.startStream({ onSnapshot: note, onUpdate: note, onStreamError: (code) => errors.push(code), onClose: () => {} });
    await until(() => auths.length === 1);
    assert.equal(auths[0].patches, true);
    const first = auths[0].streamNonce;
    await say(first, 1, { type: "hello" });
    await say(first, 2, snapshot("a"));
    await say(first, 3, patch(2, "a", "b"));
    await until(() => seen.length === 2);

    // The fourth message never arrives, and more were already on their way when the phone noticed.
    await say(first, 5, patch(4, "a", "b", "c", "d"));
    await say(first, 6, patch(5, "a", "b", "c", "d", "e"));
    await say(first, 7, patch(6, "a", "b", "c", "d", "e", "f"));
    await until(() => auths.length === 2);
    const second = auths[1].streamNonce;
    await say(second, 1, { type: "hello" });
    await say(second, 2, snapshot("a", "b", "c", "d", "e", "f"));
    await say(second, 3, patch(2, "a", "b", "c", "d", "e", "f", "g"));
    await until(() => seen.length === 4);
    assert.deepEqual(seen, ["a", "a b", "a b c d e f", "a b c d e f g"]);
    assert.equal(auths.length, 2);
    assert.deepEqual(errors, []);
    // The goodbye names its stream, so the computer never ends one that was opened after it.
    client.close();
    assert.deepEqual(goodbyes, [second]);
  } finally {
    client.close();
    globalThis.WebSocket = original;
  }
});

test("a Relay connection that died while the page was frozen is noticed at once", async () => {
  const key = await keyFromSecret("token");
  let answers = true;
  class FakeSocket {
    static OPEN = 1;
    readyState = 1;
    constructor() { setTimeout(() => this.onmessage({ data: JSON.stringify({ t: "challenge", nonce: "nonce" }) }), 0); }
    send(text) {
      if (text === "ping") { if (answers) setTimeout(() => this.onmessage({ data: "pong" }), 0); return; }
      if (JSON.parse(text).t === "hello") setTimeout(() => this.onmessage({ data: JSON.stringify({ t: "ready", nodeOnline: true }) }), 0);
    }
    close() { this.readyState = 3; }
  }
  const original = globalThis.WebSocket;
  globalThis.WebSocket = FakeSocket;
  const closed = [];
  const client = new MobileRelayClient("https://relay.example.com", "room", crypto.randomBytes(32), "phone", key);
  try {
    await client.startStream({ onSnapshot: () => {}, onUpdate: () => {}, onStreamError: () => {}, onClose: (reason) => closed.push(reason) });
    assert.equal(await client.checkAlive(60), true);
    assert.equal(client.connected, true);
    answers = false;
    assert.equal(await client.checkAlive(60), false);
    assert.equal(client.connected, false);
    assert.deepEqual(closed, ["Relay did not answer"]);
    assert.equal(await client.checkAlive(60), false);
    assert.equal(closed.length, 1);
  } finally {
    client.close();
    globalThis.WebSocket = original;
  }
});
