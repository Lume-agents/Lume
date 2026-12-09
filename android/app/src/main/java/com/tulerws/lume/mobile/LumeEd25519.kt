package com.tulerws.lume.mobile

import java.math.BigInteger
import java.security.MessageDigest
import java.security.SecureRandom

/**
 * Compact RFC 8032 Ed25519 signer compatible with Android API 26+ (no JDK 15 / API 33 requirement).
 */
internal object LumeEd25519 {
    private val P: BigInteger = BigInteger.ONE.shiftLeft(255).subtract(BigInteger.valueOf(19))
    private val L: BigInteger = BigInteger.ONE.shiftLeft(252)
        .add(BigInteger("27742317777372353535851937790883648493"))
    private val D: BigInteger =
        BigInteger("37095705934669439343138083508754565189542113879843219016388785533085940283555")
    private val BX: BigInteger =
        BigInteger("15112221349535400772501151409588531511454012693041857206046113283949847762202")
    private val BY: BigInteger =
        BigInteger("46316835694926478169428394003475163141307993866256225615783033603165251855960")
    private val TWO: BigInteger = BigInteger.valueOf(2)
    private val P_MINUS_2: BigInteger = P.subtract(TWO)
    private val random = SecureRandom()

    private data class ExtPoint(
        val x: BigInteger,
        val y: BigInteger,
        val z: BigInteger,
        val t: BigInteger,
    )

    private val IDENTITY = ExtPoint(BigInteger.ZERO, BigInteger.ONE, BigInteger.ONE, BigInteger.ZERO)
    private val BASE = ExtPoint(BX, BY, BigInteger.ONE, mod(BX.multiply(BY)))

    fun generateSeed(): ByteArray {
        val seed = ByteArray(32)
        random.nextBytes(seed)
        return seed
    }

    fun publicKey(seed: ByteArray): ByteArray {
        require(seed.size == 32) { "Ed25519 seed must be 32 bytes" }
        val h = sha512(seed)
        val s = clampScalar(h)
        return encodePoint(scalarMul(s, BASE))
    }

    fun sign(message: ByteArray, seed: ByteArray, knownPublicKey: ByteArray? = null): ByteArray {
        require(seed.size == 32) { "Ed25519 seed must be 32 bytes" }
        val h = sha512(seed)
        val s = clampScalar(h)
        val prefix = h.copyOfRange(32, 64)
        val pub = if (knownPublicKey != null && knownPublicKey.size == 32) {
            knownPublicKey
        } else {
            encodePoint(scalarMul(s, BASE))
        }
        val r = mod(leBytesToBigInt(sha512(prefix, message)), L)
        val rEncoded = encodePoint(scalarMul(r, BASE))
        val k = mod(leBytesToBigInt(sha512(rEncoded, pub, message)), L)
        val sigS = mod(r.add(k.multiply(s)), L)
        val signature = ByteArray(64)
        System.arraycopy(rEncoded, 0, signature, 0, 32)
        System.arraycopy(bigIntToLeBytes(sigS, 32), 0, signature, 32, 32)
        return signature
    }

    private fun mod(value: BigInteger, modulus: BigInteger = P): BigInteger {
        val result = value.mod(modulus)
        return if (result.signum() < 0) result.add(modulus) else result
    }

    private fun pointAdd(p1: ExtPoint, p2: ExtPoint): ExtPoint {
        val a = mod(p1.y.subtract(p1.x).multiply(p2.y.subtract(p2.x)))
        val b = mod(p1.y.add(p1.x).multiply(p2.y.add(p2.x)))
        val c = mod(TWO.multiply(D).multiply(p1.t).multiply(p2.t))
        val d = mod(TWO.multiply(p1.z).multiply(p2.z))
        val e = mod(b.subtract(a))
        val f = mod(d.subtract(c))
        val g = mod(d.add(c))
        val h = mod(b.add(a))
        return ExtPoint(
            mod(e.multiply(f)),
            mod(g.multiply(h)),
            mod(f.multiply(g)),
            mod(e.multiply(h)),
        )
    }

    // Dedicated twisted Edwards doubling (a = -1, dbl-2008-hwcd) — avoids multiplying by D on every bit.
    private fun pointDouble(p: ExtPoint): ExtPoint {
        val a = mod(p.x.multiply(p.x))
        val b = mod(p.y.multiply(p.y))
        val c = mod(TWO.multiply(p.z.multiply(p.z)))
        val d = mod(a.negate())
        val xPlusY = p.x.add(p.y)
        val e = mod(xPlusY.multiply(xPlusY).subtract(a).subtract(b))
        val g = mod(d.add(b))
        val f = mod(g.subtract(c))
        val h = mod(d.subtract(b))
        return ExtPoint(
            mod(e.multiply(f)),
            mod(g.multiply(h)),
            mod(f.multiply(g)),
            mod(e.multiply(h)),
        )
    }

    private fun scalarMul(scalar: BigInteger, point: ExtPoint): ExtPoint {
        var r = IDENTITY
        var q = point
        var k = scalar
        while (k.signum() > 0) {
            if (k.testBit(0)) r = pointAdd(r, q)
            q = pointDouble(q)
            k = k.shiftRight(1)
        }
        return r
    }

    private fun encodePoint(point: ExtPoint): ByteArray {
        val zInv = point.z.modPow(P_MINUS_2, P)
        val ax = mod(point.x.multiply(zInv))
        val ay = mod(point.y.multiply(zInv))
        val out = bigIntToLeBytes(ay, 32)
        if (ax.testBit(0)) {
            out[31] = (out[31].toInt() or 0x80).toByte()
        }
        return out
    }

    private fun clampScalar(digest: ByteArray): BigInteger {
        val bytes = digest.copyOfRange(0, 32)
        bytes[0] = (bytes[0].toInt() and 248).toByte()
        bytes[31] = ((bytes[31].toInt() and 127) or 64).toByte()
        return leBytesToBigInt(bytes)
    }

    private fun leBytesToBigInt(bytes: ByteArray): BigInteger {
        val be = ByteArray(bytes.size)
        for (i in bytes.indices) {
            be[bytes.size - 1 - i] = bytes[i]
        }
        return BigInteger(1, be)
    }

    private fun bigIntToLeBytes(value: BigInteger, length: Int): ByteArray {
        val out = ByteArray(length)
        var v = value
        for (i in 0 until length) {
            out[i] = v.and(BigInteger.valueOf(0xff)).toByte()
            v = v.shiftRight(8)
        }
        return out
    }

    private fun sha512(vararg parts: ByteArray): ByteArray {
        val digest = MessageDigest.getInstance("SHA-512")
        for (part in parts) digest.update(part)
        return digest.digest()
    }
}
