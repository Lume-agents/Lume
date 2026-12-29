// Client-side Relay v1 transport for Lume Mobile (Web/PWA).
// Speaks the exact same wire protocol as src-tauri/src/relay_link.rs and src-tauri/src/mobile_relay.rs.

import type { HubEventEnvelope, HubSnapshot } from "$lib/hubProtocol";
// @ts-expect-error Node executes this module directly in tests; Vite resolves the same source in the app.
import { decodeBytes, decryptPayload, encodeBytes, encryptPayload, keyFromSecret, randomBytes, relayPairingSecret, type Envelope } from "./crypto.ts";
// @ts-expect-error Node executes this module directly in tests; Vite resolves the same source in the app.
import { ed25519PublicKey, ed25519Sign } from "./ed25519.ts";
// @ts-expect-error Node executes this module directly in tests; Vite resolves the same source in the app.
import { applySnapshotPatch, type SnapshotPatch } from "./snapshotPatch.ts";

const SIGNATURE_DOMAIN = "LUME-RELAY-V1";
const RELAY_CHUNK_BYTES = 96 * 1024;
const MAX_CHUNKS_PER_TRANSFER = 300;
const MAX_PENDING_TRANSFERS = 4;
const MAX_PENDING_BYTES = 32 * 1024 * 1024;
const MAX_CHUNK_DECODED_BYTES = RELAY_CHUNK_BYTES + 1024;
const CHUNK_TRANSFER_TTL_MS = 30_000;
const HEARTBEAT_INTERVAL_MS = 25_000;
const HEARTBEAT_TIMEOUT_MS = 65_000;

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder();

export function isAllowedRelayUrl(baseUrl: string): boolean {
  try {
    const parsed = new URL(baseUrl.trim());
    if (parsed.protocol === "https:" || parsed.protocol === "wss:") return Boolean(parsed.hostname);
    if (parsed.protocol === "http:" || parsed.protocol === "ws:") {
      return parsed.hostname === "localhost" || parsed.hostname === "127.0.0.1" || parsed.hostname === "[::1]" || parsed.hostname === "::1";
    }
    return false;
  } catch {
    return false;
  }
}

export function relayWebsocketUrl(baseUrl: string, room: string): string {
  const trimmed = baseUrl.trim().replace(/\/+$/, "");
  if (!isAllowedRelayUrl(trimmed)) throw new Error("Invalid or insecure Relay URL");
  let wsBase: string;
  if (trimmed.startsWith("https://")) wsBase = `wss://${trimmed.slice("https://".length)}`;
  else if (trimmed.startsWith("http://")) wsBase = `ws://${trimmed.slice("http://".length)}`;
  else if (trimmed.startsWith("wss://") || trimmed.startsWith("ws://")) wsBase = trimmed;
  else throw new Error("Invalid Relay URL");
  return `${wsBase}/v1/rooms/${encodeURIComponent(room)}/connect`;
}

type RelayMobileWire =
  | { kind: "chunk"; transferId: string; index: number; total: number; data: string }
  | { kind: "pair_request"; requestId: string; nonce: string; ciphertext: string }
  | { kind: "pair_response"; requestId: string; status: number; nonce?: string; ciphertext?: string; error?: { code: string; message: string } }
  | { kind: "secure_request"; requestId: string; deviceId: string; nonce: string; ciphertext: string }
  | { kind: "secure_response"; requestId: string; status: number; nonce?: string; ciphertext?: string; error?: { code: string; message: string } }
  | { kind: "stream_auth"; deviceId: string; nonce: string; ciphertext: string }
  | { kind: "stream_message"; sequence: number; nonce: string; ciphertext: string }
  | { kind: "stream_error"; code: string; message: string }
  | { kind: "stream_close"; streamNonce: string };

export class RelayHttpError extends Error {
  status: number;
  code: string;
  fromRelay: boolean;
  constructor(status: number, code: string, message: string, fromRelay = false) {
    super(message);
    this.status = status;
    this.code = code;
    this.fromRelay = fromRelay;
  }
}

export class ChunkReassembler {
  private transfers = new Map<string, { total: number; parts: Array<Uint8Array | null>; received: number; bytes: number; createdAt: number }>();
  private totalBytes = 0;

  push(transferId: string, index: number, total: number, dataB64: string): Uint8Array | null {
    if (total <= 0 || total > MAX_CHUNKS_PER_TRANSFER || index < 0 || index >= total) return null;
    const now = Date.now();
    for (const [id, item] of this.transfers) {
      if (now - item.createdAt > CHUNK_TRANSFER_TTL_MS) {
        this.totalBytes = Math.max(0, this.totalBytes - item.bytes);
        this.transfers.delete(id);
      }
    }
    const bytes = decodeBytes(dataB64);
    if (bytes.byteLength > MAX_CHUNK_DECODED_BYTES) return null;
    if (this.totalBytes + bytes.byteLength > MAX_PENDING_BYTES) return null;
    let transfer = this.transfers.get(transferId);
    if (!transfer) {
      if (this.transfers.size >= MAX_PENDING_TRANSFERS) return null;
      transfer = { total, parts: Array(total).fill(null), received: 0, bytes: 0, createdAt: now };
      this.transfers.set(transferId, transfer);
    }
    if (transfer.total !== total) {
      this.totalBytes = Math.max(0, this.totalBytes - transfer.bytes);
      this.transfers.delete(transferId);
      return null;
    }
    if (!transfer.parts[index]) {
      transfer.parts[index] = bytes;
      transfer.received += 1;
      transfer.bytes += bytes.byteLength;
      this.totalBytes += bytes.byteLength;
    }
    if (transfer.received === transfer.total) {
      this.totalBytes = Math.max(0, this.totalBytes - transfer.bytes);
      this.transfers.delete(transferId);
      const totalLen = transfer.parts.reduce((sum, part) => sum + (part?.byteLength ?? 0), 0);
      const joined = new Uint8Array(totalLen);
      let offset = 0;
      for (const part of transfer.parts) {
        if (!part) continue;
        joined.set(part, offset);
        offset += part.byteLength;
      }
      return joined;
    }
    return null;
  }

  clear() {
    this.transfers.clear();
    this.totalBytes = 0;
  }
}

export function encodeWireFrames(message: RelayMobileWire): Uint8Array[] {
  const raw = textEncoder.encode(JSON.stringify(message));
  if (raw.byteLength <= RELAY_CHUNK_BYTES) return [raw];
  const total = Math.ceil(raw.byteLength / RELAY_CHUNK_BYTES);
  if (total > MAX_CHUNKS_PER_TRANSFER) throw new Error("Message exceeds Relay size limit");
  const transferId = encodeBytes(randomBytes(9));
  const frames: Uint8Array[] = [];
  for (let index = 0; index < total; index += 1) {
    const slice = raw.subarray(index * RELAY_CHUNK_BYTES, (index + 1) * RELAY_CHUNK_BYTES);
    const chunk: RelayMobileWire = {
      kind: "chunk",
      transferId,
      index,
      total,
      data: encodeBytes(slice),
    };
    frames.push(textEncoder.encode(JSON.stringify(chunk)));
  }
  return frames;
}

type PendingRequest = {
  resolve: (wire: RelayMobileWire) => void;
  reject: (error: Error) => void;
  timer: ReturnType<typeof setTimeout>;
};

export type RelayStreamHandlers = {
  onSnapshot: (snapshot: HubSnapshot, sequence?: number) => void;
  onUpdate: (snapshot: HubSnapshot, events: HubEventEnvelope[]) => void;
  onStreamError: (code: string, message: string) => void;
  onClose: (reason: string) => void;
  onNodePresence?: (online: boolean) => void;
};

let msgCounter = 1;
function nextMsgId() {
  msgCounter += 1;
  return `c${msgCounter}`;
}

async function openAuthenticatedSocket(
  relayUrl: string,
  room: string,
  seed: Uint8Array,
  pairing?: string,
  timeoutMs = 12_000,
  cachedPublicKey?: Uint8Array,
): Promise<{ socket: WebSocket; nodeOnline?: boolean }> {
  const url = relayWebsocketUrl(relayUrl, room);
  const publicKey = cachedPublicKey ?? (await ed25519PublicKey(seed));
  const publicKeyB64 = encodeBytes(publicKey);

  return new Promise((resolve, reject) => {
    let settled = false;
    const socket = new WebSocket(url);
    const timer = setTimeout(() => {
      if (settled) return;
      settled = true;
      try { socket.close(); } catch { /* ignore */ }
      reject(new Error("Timed out connecting to Relay"));
    }, timeoutMs);

    const fail = (error: Error) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      try { socket.close(); } catch { /* ignore */ }
      reject(error);
    };

    socket.onerror = () => fail(new Error("Could not connect to Relay"));
    socket.onclose = (event) => {
      if (!settled) fail(new Error(event.reason || "Relay closed during handshake"));
    };
    socket.onmessage = async (event) => {
      if (settled || typeof event.data !== "string") return;
      let frame: any;
      try { frame = JSON.parse(event.data); } catch { return; }
      if (frame.t === "challenge" && typeof frame.nonce === "string") {
        try {
          const message = textEncoder.encode(`${SIGNATURE_DOMAIN}\n${room}\n${frame.nonce}\nclient`);
          const signature = await ed25519Sign(message, seed, publicKey);
          const hello: Record<string, unknown> = {
            t: "hello",
            role: "client",
            publicKey: publicKeyB64,
            signature: encodeBytes(signature),
          };
          if (pairing) hello.pairing = pairing;
          socket.send(JSON.stringify(hello));
        } catch (error) {
          fail(error instanceof Error ? error : new Error(String(error)));
        }
        return;
      }
      if (frame.t === "ready") {
        settled = true;
        clearTimeout(timer);
        resolve({
          socket,
          nodeOnline: typeof frame.nodeOnline === "boolean" ? frame.nodeOnline : undefined,
        });
        return;
      }
      if (frame.t === "error") {
        fail(
          new RelayHttpError(
            401,
            String(frame.code || "relay_error"),
            `Relay rejected connection (${frame.code || "unknown"})`,
            true,
          ),
        );
      }
    };
  });
}

export async function pairOverRelay(options: {
  relayUrl: string;
  room: string;
  seed: Uint8Array;
  code: string;
  deviceName: string;
  timeoutMs?: number;
}): Promise<any> {
  const { relayUrl, room, seed, code, deviceName, timeoutMs = 15_000 } = options;
  const pairingSecret = await relayPairingSecret(code);
  const publicKey = await ed25519PublicKey(seed);
  const publicKeyB64 = encodeBytes(publicKey);
  const { socket } = await openAuthenticatedSocket(relayUrl, room, seed, pairingSecret, timeoutMs, publicKey);
  const reassembler = new ChunkReassembler();
  const pairingKey = await keyFromSecret(code);
  const requestId = encodeBytes(randomBytes(9));

  try {
    const envelope = await encryptPayload(
      pairingKey,
      { deviceName, timestamp: Date.now(), relayPublicKey: publicKeyB64 },
      "lume-pair-request-v1",
    );
    const responsePromise = new Promise<RelayMobileWire>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("Timed out waiting for Desktop pairing response over Relay")), timeoutMs);
      socket.onclose = () => {
        clearTimeout(timer);
        reject(new Error("Relay connection closed during pairing"));
      };
      socket.onerror = () => {
        clearTimeout(timer);
        reject(new Error("Relay error during pairing"));
      };
      socket.onmessage = (event) => {
        if (typeof event.data !== "string" || event.data === "pong") return;
        let frame: any;
        try { frame = JSON.parse(event.data); } catch { return; }
        if (frame.t !== "msg" || typeof frame.c !== "string") return;
        let wire: RelayMobileWire;
        try {
          const decoded = decodeBytes(frame.c);
          wire = JSON.parse(textDecoder.decode(decoded)) as RelayMobileWire;
          if (wire.kind === "chunk") {
            const joined = reassembler.push(wire.transferId, wire.index, wire.total, wire.data);
            if (!joined) return;
            wire = JSON.parse(textDecoder.decode(joined)) as RelayMobileWire;
          }
        } catch {
          return;
        }
        if (wire.kind === "pair_response" && wire.requestId === requestId) {
          clearTimeout(timer);
          resolve(wire);
        }
      };
    });

    for (const rawFrame of encodeWireFrames({
      kind: "pair_request",
      requestId,
      nonce: envelope.nonce,
      ciphertext: envelope.ciphertext,
    })) {
      socket.send(JSON.stringify({ t: "msg", id: nextMsgId(), c: encodeBytes(rawFrame) }));
    }

    const reply = await responsePromise;
    if (reply.kind !== "pair_response") throw new Error("Unexpected Relay pairing response");
    if (reply.status < 200 || reply.status >= 300 || !reply.nonce || !reply.ciphertext) {
      throw new RelayHttpError(
        reply.status || 401,
        reply.error?.code || "pairing_failed",
        reply.error?.message || `Pairing over Relay failed (${reply.status})`,
      );
    }
    return await decryptPayload<any>(
      pairingKey,
      { nonce: reply.nonce, ciphertext: reply.ciphertext },
      "lume-pair-response-v1",
    );
  } finally {
    try { socket.close(); } catch { /* ignore */ }
  }
}

export class MobileRelayClient {
  private socket: WebSocket | null = null;
  private heartbeatTimer: ReturnType<typeof setInterval> | undefined;
  private reassembler = new ChunkReassembler();
  private pending = new Map<string, PendingRequest>();
  private streamNonce: string | null = null;
  private streamSequence = 0;
  /** The snapshot this stream has brought so far, and the message it is from: what the next patch builds on. */
  private streamSnapshot: HubSnapshot | null = null;
  private streamSnapshotSequence = 0;
  private streamHandlers: RelayStreamHandlers | null = null;
  private frameQueue: Promise<void> = Promise.resolve();
  private publicKeyCache: Uint8Array | undefined;
  private closed = false;
  private lastActivityAt = 0;
  private messagesHeard = 0;
  nodeOnline: boolean | undefined;

  readonly relayUrl: string;
  readonly room: string;
  private seed: Uint8Array;
  private deviceId: string;
  private transportKey: CryptoKey;

  constructor(
    relayUrl: string,
    room: string,
    seed: Uint8Array,
    deviceId: string,
    transportKey: CryptoKey,
  ) {
    this.relayUrl = relayUrl;
    this.room = room;
    this.seed = seed;
    this.deviceId = deviceId;
    this.transportKey = transportKey;
  }

  get connected() {
    return !this.closed && this.socket?.readyState === WebSocket.OPEN;
  }

  async connect(timeoutMs = 12_000): Promise<void> {
    if (this.connected) return;
    this.closed = false;
    this.publicKeyCache ||= await ed25519PublicKey(this.seed);
    const { socket, nodeOnline } = await openAuthenticatedSocket(
      this.relayUrl,
      this.room,
      this.seed,
      undefined,
      timeoutMs,
      this.publicKeyCache,
    );
    this.socket = socket;
    this.nodeOnline = nodeOnline;
    this.lastActivityAt = Date.now();
    this.reassembler.clear();
    this.frameQueue = Promise.resolve();

    socket.onmessage = (event) => {
      this.lastActivityAt = Date.now();
      this.messagesHeard += 1;
      if (typeof event.data !== "string" || event.data === "pong") return;
      const raw = event.data;
      this.frameQueue = this.frameQueue
        .then(() => this.handleRawFrame(raw))
        .catch(() => undefined);
    };
    socket.onclose = (event) => {
      this.handleDisconnect(event.reason || "Relay disconnected");
    };
    socket.onerror = () => {
      this.handleDisconnect("Relay connection error");
    };

    clearInterval(this.heartbeatTimer);
    this.heartbeatTimer = setInterval(() => {
      if (this.socket?.readyState === WebSocket.OPEN) {
        if (Date.now() - this.lastActivityAt > HEARTBEAT_TIMEOUT_MS) {
          try { this.socket.close(4000, "heartbeat-timeout"); } catch { /* ignore */ }
          this.handleDisconnect("Relay heartbeat timed out");
          return;
        }
        try { this.socket.send("ping"); } catch { /* ignore */ }
      }
    }, HEARTBEAT_INTERVAL_MS);
  }

  /** Asks the Relay for an answer. Without one the connection is dropped, so whoever uses it opens another. */
  async checkAlive(timeoutMs = 1_500): Promise<boolean> {
    const socket = this.socket;
    if (!socket || !this.connected) return false;
    const heardBefore = this.messagesHeard;
    try { socket.send("ping"); } catch { /* No answer comes, as below. */ }
    const until = Date.now() + timeoutMs;
    do {
      await new Promise((resolve) => setTimeout(resolve, 50));
      if (this.closed || this.socket !== socket) return false;
      if (this.messagesHeard !== heardBefore) return true;
    } while (Date.now() < until);
    try { socket.close(4000, "no-answer"); } catch { /* ignore */ }
    this.handleDisconnect("Relay did not answer");
    return false;
  }

  private sendWire(wire: RelayMobileWire) {
    if (!this.socket || this.socket.readyState !== WebSocket.OPEN) {
      throw new Error("Relay is not connected");
    }
    for (const frame of encodeWireFrames(wire)) {
      this.socket.send(JSON.stringify({ t: "msg", id: nextMsgId(), c: encodeBytes(frame) }));
    }
  }

  async request(path: string, method: string, body: unknown, timeoutMs = 20_000): Promise<any> {
    if (!this.connected) await this.connect();
    const requestId = encodeBytes(randomBytes(9));
    const requestNonce = encodeBytes(randomBytes(16));
    const envelope = await encryptPayload(
      this.transportKey,
      { method, path, body, timestamp: Date.now(), requestNonce },
      "lume-secure-request-v1",
    );

    const wirePromise = new Promise<RelayMobileWire>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(requestId);
        reject(new Error("Relay request timed out"));
      }, timeoutMs);
      this.pending.set(requestId, { resolve, reject, timer });
    });

    try {
      this.sendWire({
        kind: "secure_request",
        requestId,
        deviceId: this.deviceId,
        nonce: envelope.nonce,
        ciphertext: envelope.ciphertext,
      });
    } catch (error) {
      const pending = this.pending.get(requestId);
      if (pending) {
        clearTimeout(pending.timer);
        this.pending.delete(requestId);
      }
      throw error;
    }

    const reply = await wirePromise;
    if (reply.kind !== "secure_response") {
      throw new Error("Unexpected Relay response");
    }
    if (reply.status < 200 || reply.status >= 300 || !reply.nonce || !reply.ciphertext) {
      throw new RelayHttpError(
        reply.status || 500,
        reply.error?.code || "relay_request_failed",
        reply.error?.message || `Lume returned ${reply.status}`,
      );
    }
    const secure = await decryptPayload<{ status: number; body: any }>(
      this.transportKey,
      { nonce: reply.nonce, ciphertext: reply.ciphertext } as Envelope,
      `lume-secure-response-v1:${requestNonce}`,
    );
    if (secure.status < 200 || secure.status >= 300) {
      throw new RelayHttpError(
        secure.status,
        secure.body?.error?.code || "request_failed",
        secure.body?.error?.message || `Lume returned ${secure.status}`,
      );
    }
    return secure.body;
  }

  private async sendStreamAuth(): Promise<void> {
    if (!this.connected) return;
    const nextNonce = encodeBytes(randomBytes(18));
    this.streamNonce = nextNonce;
    this.streamSequence = 0;
    this.streamSnapshot = null;
    const envelope = await encryptPayload(
      this.transportKey,
      {
        timestamp: Date.now(),
        requestNonce: encodeBytes(randomBytes(16)),
        streamNonce: nextNonce,
        patches: true,
      },
      "lume-stream-auth-v1",
    );
    if (!this.connected || this.streamNonce !== nextNonce) return;
    this.sendWire({
      kind: "stream_auth",
      deviceId: this.deviceId,
      nonce: envelope.nonce,
      ciphertext: envelope.ciphertext,
    });
  }

  async startStream(handlers: RelayStreamHandlers): Promise<void> {
    if (!this.connected) await this.connect();
    this.streamHandlers = handlers;
    if (this.nodeOnline === false) {
      handlers.onNodePresence?.(false);
      return;
    }
    await this.sendStreamAuth();
  }

  close() {
    if (this.closed) return;
    this.closed = true;
    clearInterval(this.heartbeatTimer);
    this.heartbeatTimer = undefined;
    if (this.socket?.readyState === WebSocket.OPEN && this.streamNonce) {
      try { this.sendWire({ kind: "stream_close", streamNonce: this.streamNonce }); } catch { /* ignore */ }
    }
    const socket = this.socket;
    this.socket = null;
    this.streamNonce = null;
    this.streamHandlers = null;
    this.reassembler.clear();
    for (const [, pending] of this.pending) {
      clearTimeout(pending.timer);
      pending.reject(new Error("Relay closed"));
    }
    this.pending.clear();
    if (socket) {
      try { socket.close(); } catch { /* ignore */ }
    }
  }

  private handleDisconnect(reason: string) {
    if (this.closed) return;
    const handlers = this.streamHandlers;
    this.closed = true;
    clearInterval(this.heartbeatTimer);
    this.heartbeatTimer = undefined;
    this.socket = null;
    this.streamNonce = null;
    this.streamHandlers = null;
    this.reassembler.clear();
    for (const [, pending] of this.pending) {
      clearTimeout(pending.timer);
      pending.reject(new Error(reason));
    }
    this.pending.clear();
    handlers?.onClose(reason);
  }

  private async handleRawFrame(text: string) {
    if (this.closed) return;
    let frame: any;
    try { frame = JSON.parse(text); } catch { return; }
    if (frame.t === "presence" && frame.role === "node") {
      const online = Boolean(frame.online);
      this.nodeOnline = online;
      this.streamHandlers?.onNodePresence?.(online);
      if (online && this.streamHandlers && this.connected) {
        try {
          await this.sendStreamAuth();
        } catch {
          // Disconnect handler will recover on socket failure.
        }
      }
      return;
    }
    if (frame.t !== "msg" || typeof frame.c !== "string") return;

    let wire: RelayMobileWire;
    try {
      const bytes = decodeBytes(frame.c);
      wire = JSON.parse(textDecoder.decode(bytes)) as RelayMobileWire;
      if (wire.kind === "chunk") {
        const joined = this.reassembler.push(wire.transferId, wire.index, wire.total, wire.data);
        if (!joined) return;
        wire = JSON.parse(textDecoder.decode(joined)) as RelayMobileWire;
      }
    } catch {
      return;
    }

    if (wire.kind === "secure_response") {
      const pending = this.pending.get(wire.requestId);
      if (pending) {
        clearTimeout(pending.timer);
        this.pending.delete(wire.requestId);
        pending.resolve(wire);
      }
      return;
    }

    if (wire.kind === "stream_error") {
      this.streamHandlers?.onStreamError(wire.code, wire.message);
      return;
    }

    if (wire.kind === "stream_message" && this.streamNonce && this.streamHandlers) {
      const expected = this.streamSequence + 1;
      if (wire.sequence < expected) return;
      if (wire.sequence > expected) {
        // A message was lost on the way: the stream starts over with a whole snapshot. Before its first message, these
        // are what the computer had already sent on the one before.
        if (this.streamSequence > 0) await this.sendStreamAuth();
        return;
      }
      const expectedNonce = this.streamNonce;
      const handlers = this.streamHandlers;
      try {
        const msg = await decryptPayload<any>(
          this.transportKey,
          { nonce: wire.nonce, ciphertext: wire.ciphertext },
          `lume-stream-message-v1:${expectedNonce}:${wire.sequence}`,
        );
        if (this.closed || this.streamNonce !== expectedNonce) return;
        this.streamSequence = expected;
        if (msg.type === "snapshot" && msg.snapshot) {
          this.streamSnapshot = msg.snapshot as HubSnapshot;
          this.streamSnapshotSequence = expected;
          handlers.onSnapshot(this.streamSnapshot, msg.sequence);
        } else if (msg.type === "patch" && msg.patch) {
          const patch = msg.patch as SnapshotPatch;
          const next = this.streamSnapshot && patch.base === this.streamSnapshotSequence
            ? applySnapshotPatch(this.streamSnapshot, patch)
            : null;
          if (!next) {
            await this.sendStreamAuth();
            return;
          }
          this.streamSnapshot = next;
          this.streamSnapshotSequence = expected;
          handlers.onUpdate(next, msg.events || []);
        } else if (msg.type === "update" && msg.snapshot) {
          handlers.onUpdate(msg.snapshot as HubSnapshot, msg.events || []);
        } else if (msg.type === "error") {
          handlers.onStreamError(String(msg.code || "stream_error"), String(msg.message || "Stream error"));
        }
      } catch {
        if (!this.closed && this.streamNonce === expectedNonce) {
          handlers.onStreamError("decrypt_failed", "Could not decrypt Relay stream message");
        }
      }
    }
  }
}
