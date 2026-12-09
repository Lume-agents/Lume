// The Lume protocol's encryption, unchanged from the first mobile app: AES-256-GCM with a key derived
// from the pairing code (while pairing) or the device token (afterwards), and a purpose-bound AAD.

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder();

export type Envelope = { nonce: string; ciphertext: string };

export const randomBytes = (length: number) => crypto.getRandomValues(new Uint8Array(length));

export const encodeBytes = (value: ArrayBuffer | Uint8Array) => {
  const bytes = value instanceof Uint8Array ? value : new Uint8Array(value);
  let binary = "";
  const chunkSize = 0x8000;
  for (let offset = 0; offset < bytes.length; offset += chunkSize) {
    const slice = bytes.subarray(offset, offset + chunkSize);
    binary += String.fromCharCode(...slice);
  }
  return btoa(binary).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
};

export const decodeBytes = (value: string) => {
  const base64 = value.replaceAll("-", "+").replaceAll("_", "/");
  const padded = base64 + "=".repeat((4 - (base64.length % 4)) % 4);
  return Uint8Array.from(atob(padded), (character) => character.charCodeAt(0));
};

export async function sha256(data: Uint8Array | string): Promise<Uint8Array> {
  const bytes = typeof data === "string" ? textEncoder.encode(data) : data;
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return new Uint8Array(await crypto.subtle.digest("SHA-256", copy));
}

export async function relayPairingSecret(code: string): Promise<string> {
  return encodeBytes(await sha256(`lume-mobile-relay-pair-v1:${code}`));
}

export async function keyFromSecret(secret: string) {
  const digest = await sha256(secret);
  const copy = new Uint8Array(digest.byteLength);
  copy.set(digest);
  return crypto.subtle.importKey("raw", copy, "AES-GCM", false, ["encrypt", "decrypt"]);
}

export async function encryptPayload(key: CryptoKey, payload: unknown, aad: string): Promise<Envelope> {
  const nonce = randomBytes(12);
  const ciphertext = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv: nonce, additionalData: textEncoder.encode(aad) },
    key,
    textEncoder.encode(JSON.stringify(payload)),
  );
  return { nonce: encodeBytes(nonce), ciphertext: encodeBytes(ciphertext) };
}

export async function decryptPayload<T = unknown>(key: CryptoKey, envelope: Envelope, aad: string): Promise<T> {
  const plaintext = await crypto.subtle.decrypt(
    { name: "AES-GCM", iv: decodeBytes(envelope.nonce), additionalData: textEncoder.encode(aad) },
    key,
    decodeBytes(envelope.ciphertext),
  );
  return JSON.parse(textDecoder.decode(plaintext)) as T;
}
