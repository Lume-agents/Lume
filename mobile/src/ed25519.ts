// Compact RFC 8032 Ed25519 implementation using BigInt + WebCrypto SHA-512.
// Works across all mobile browsers, iOS Safari, and older Android WebViews without external dependencies.

const P = (1n << 255n) - 19n;
const L = (1n << 252n) + 27742317777372353535851937790883648493n;
const D = 37095705934669439343138083508754565189542113879843219016388785533085940283555n;
const BX = 15112221349535400772501151409588531511454012693041857206046113283949847762202n;
const BY = 46316835694926478169428394003475163141307993866256225615783033603165251855960n;

type ExtPoint = [bigint, bigint, bigint, bigint];
const IDENTITY: ExtPoint = [0n, 1n, 1n, 0n];
const BASE: ExtPoint = [BX, BY, 1n, mod(BX * BY)];

function mod(a: bigint, m = P): bigint {
  const r = a % m;
  return r >= 0n ? r : r + m;
}

function modPow(base: bigint, exp: bigint, m = P): bigint {
  let result = 1n;
  let b = mod(base, m);
  let e = exp;
  while (e > 0n) {
    if (e & 1n) result = (result * b) % m;
    b = (b * b) % m;
    e >>= 1n;
  }
  return result;
}

function modInv(a: bigint): bigint {
  return modPow(a, P - 2n, P);
}

function pointAdd(p1: ExtPoint, p2: ExtPoint): ExtPoint {
  const [x1, y1, z1, t1] = p1;
  const [x2, y2, z2, t2] = p2;
  const a = mod((y1 - x1) * (y2 - x2));
  const b = mod((y1 + x1) * (y2 + x2));
  const c = mod(2n * D * t1 * t2);
  const d = mod(2n * z1 * z2);
  const e = mod(b - a);
  const f = mod(d - c);
  const g = mod(d + c);
  const h = mod(b + a);
  return [mod(e * f), mod(g * h), mod(f * g), mod(e * h)];
}

// Dedicated twisted Edwards doubling (a = -1, dbl-2008-hwcd) — avoids multiplying by D on every bit.
function pointDouble(p: ExtPoint): ExtPoint {
  const [x1, y1, z1] = p;
  const a = mod(x1 * x1);
  const b = mod(y1 * y1);
  const c = mod(2n * z1 * z1);
  const d = mod(-a);
  const xPlusY = x1 + y1;
  const e = mod(xPlusY * xPlusY - a - b);
  const g = mod(d + b);
  const f = mod(g - c);
  const h = mod(d - b);
  return [mod(e * f), mod(g * h), mod(f * g), mod(e * h)];
}

function scalarMul(scalar: bigint, point: ExtPoint = BASE): ExtPoint {
  let r: ExtPoint = IDENTITY;
  let q: ExtPoint = point;
  let k = scalar;
  while (k > 0n) {
    if (k & 1n) r = pointAdd(r, q);
    q = pointDouble(q);
    k >>= 1n;
  }
  return r;
}

function encodePoint(point: ExtPoint): Uint8Array {
  const [x, y, z] = point;
  const zInv = modInv(z);
  const ax = mod(x * zInv);
  const ay = mod(y * zInv);
  const out = bigIntToLeBytes(ay, 32);
  if (ax & 1n) out[31] |= 0x80;
  return out;
}

function leBytesToBigInt(bytes: Uint8Array): bigint {
  let value = 0n;
  for (let i = bytes.length - 1; i >= 0; i -= 1) {
    value = (value << 8n) | BigInt(bytes[i]);
  }
  return value;
}

function bigIntToLeBytes(value: bigint, length: number): Uint8Array {
  const out = new Uint8Array(length);
  let v = value;
  for (let i = 0; i < length; i += 1) {
    out[i] = Number(v & 0xffn);
    v >>= 8n;
  }
  return out;
}

async function sha512(...chunks: Uint8Array[]): Promise<Uint8Array> {
  const total = chunks.reduce((sum, part) => sum + part.byteLength, 0);
  const merged = new Uint8Array(total);
  let offset = 0;
  for (const part of chunks) {
    merged.set(part, offset);
    offset += part.byteLength;
  }
  return new Uint8Array(await crypto.subtle.digest("SHA-512", merged));
}

function clampScalar(digest: Uint8Array): bigint {
  const bytes = digest.slice(0, 32);
  bytes[0] &= 248;
  bytes[31] &= 127;
  bytes[31] |= 64;
  return leBytesToBigInt(bytes);
}

const PKCS8_ED25519_PREFIX = new Uint8Array([
  0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06,
  0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
]);

let nativeEd25519Supported: boolean | null = null;

function pkcs8FromSeed(seed: Uint8Array): ArrayBuffer {
  const out = new Uint8Array(new ArrayBuffer(PKCS8_ED25519_PREFIX.length + 32));
  out.set(PKCS8_ED25519_PREFIX, 0);
  out.set(seed, PKCS8_ED25519_PREFIX.length);
  return out.buffer;
}

function decodeBase64Url(value: string): Uint8Array {
  const padded = value.replace(/-/g, "+").replace(/_/g, "/") + "=".repeat((4 - (value.length % 4)) % 4);
  const binary = atob(padded);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) out[i] = binary.charCodeAt(i);
  return out;
}

function toArrayBuffer(bytes: Uint8Array): ArrayBuffer {
  const copy = new Uint8Array(new ArrayBuffer(bytes.byteLength));
  copy.set(bytes);
  return copy.buffer;
}

async function tryNativePublicKey(seed: Uint8Array): Promise<Uint8Array | null> {
  if (nativeEd25519Supported === false || !crypto?.subtle) return null;
  try {
    const key = await crypto.subtle.importKey("pkcs8", pkcs8FromSeed(seed), { name: "Ed25519" }, true, ["sign"]);
    const jwk = await crypto.subtle.exportKey("jwk", key);
    if (typeof jwk.x === "string") {
      const pub = decodeBase64Url(jwk.x);
      if (pub.byteLength === 32) {
        nativeEd25519Supported = true;
        return pub;
      }
    }
  } catch {
    nativeEd25519Supported = false;
  }
  return null;
}

async function tryNativeSign(message: Uint8Array, seed: Uint8Array): Promise<Uint8Array | null> {
  if (nativeEd25519Supported === false || !crypto?.subtle) return null;
  try {
    const key = await crypto.subtle.importKey("pkcs8", pkcs8FromSeed(seed), { name: "Ed25519" }, false, ["sign"]);
    const sig = await crypto.subtle.sign({ name: "Ed25519" }, key, toArrayBuffer(message));
    nativeEd25519Supported = true;
    return new Uint8Array(sig);
  } catch {
    nativeEd25519Supported = false;
    return null;
  }
}

export function generateEd25519Seed(): Uint8Array {
  return crypto.getRandomValues(new Uint8Array(32));
}

export async function ed25519PublicKeyFallback(seed: Uint8Array): Promise<Uint8Array> {
  if (seed.length !== 32) throw new Error("Ed25519 seed must be 32 bytes");
  const h = await sha512(seed);
  const s = clampScalar(h);
  return encodePoint(scalarMul(s));
}

export async function ed25519SignFallback(
  message: Uint8Array,
  seed: Uint8Array,
  knownPublicKey?: Uint8Array,
): Promise<Uint8Array> {
  if (seed.length !== 32) throw new Error("Ed25519 seed must be 32 bytes");
  const h = await sha512(seed);
  const s = clampScalar(h);
  const prefix = h.subarray(32, 64);
  const pub = knownPublicKey && knownPublicKey.length === 32
    ? knownPublicKey
    : encodePoint(scalarMul(s));
  const r = mod(leBytesToBigInt(await sha512(prefix, message)), L);
  const rEncoded = encodePoint(scalarMul(r));
  const k = mod(leBytesToBigInt(await sha512(rEncoded, pub, message)), L);
  const sigS = mod(r + k * s, L);
  const signature = new Uint8Array(64);
  signature.set(rEncoded, 0);
  signature.set(bigIntToLeBytes(sigS, 32), 32);
  return signature;
}

export async function ed25519PublicKey(seed: Uint8Array): Promise<Uint8Array> {
  if (seed.length !== 32) throw new Error("Ed25519 seed must be 32 bytes");
  const native = await tryNativePublicKey(seed);
  if (native) return native;
  return ed25519PublicKeyFallback(seed);
}

export async function ed25519Sign(
  message: Uint8Array,
  seed: Uint8Array,
  knownPublicKey?: Uint8Array,
): Promise<Uint8Array> {
  if (seed.length !== 32) throw new Error("Ed25519 seed must be 32 bytes");
  const native = await tryNativeSign(message, seed);
  if (native) return native;
  return ed25519SignFallback(message, seed, knownPublicKey);
}
