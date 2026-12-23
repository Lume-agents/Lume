package com.tulerws.lume.mobile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LumeRelayProtocolTest {
    private fun hexToBytes(hex: String): ByteArray {
        val out = ByteArray(hex.length / 2)
        for (i in out.indices) {
            out[i] = hex.substring(i * 2, i * 2 + 2).toInt(16).toByte()
        }
        return out
    }

    private fun bytesToHex(bytes: ByteArray): String =
        bytes.joinToString("") { "%02x".format(it) }

    @Test
    fun ed25519MatchesRfc8032Vectors() {
        val seed1 = hexToBytes("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
        assertEquals(
            "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a",
            bytesToHex(LumeEd25519.publicKey(seed1)),
        )
        assertEquals(
            "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155" +
                "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
            bytesToHex(LumeEd25519.sign(ByteArray(0), seed1)),
        )

        val seed3 = hexToBytes("c5aa8df43f9f837bedb7442f31dcb7b166d38535076f094b85ce3a2e0b4458f7")
        val pub3 = LumeEd25519.publicKey(seed3)
        assertEquals(
            "fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025",
            bytesToHex(pub3),
        )
        assertEquals(
            "6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac" +
                "18ff9b538d16f290ae67f760984dc6594a7c15e9716ed28dc027beceea1ec40a",
            bytesToHex(LumeEd25519.sign(hexToBytes("af82"), seed3, pub3)),
        )
    }

    @Test
    fun relayWebsocketUrlConvertsSchemesAndRejectsPlaintextPublicHosts() {
        assertEquals(
            "wss://relay.lumeagents.dev/v1/rooms/abc123/connect",
            LumeRelayProtocol.websocketUrl("https://relay.lumeagents.dev/", "abc123"),
        )
        assertEquals(
            "ws://127.0.0.1:8787/v1/rooms/room1/connect",
            LumeRelayProtocol.websocketUrl("http://127.0.0.1:8787", "room1"),
        )
        assertTrue(LumeRelayProtocol.isAllowedRelayUrl("https://relay.lumeagents.dev"))
        assertTrue(LumeRelayProtocol.isAllowedRelayUrl("http://localhost:8787"))
        assertFalse(LumeRelayProtocol.isAllowedRelayUrl("http://relay.example.com"))
        assertFalse(LumeRelayProtocol.isAllowedRelayUrl("ws://relay.example.com"))
    }

    @Test
    fun aConnectionThatStopsAnsweringIsGivenUp() {
        val watch = LumeRelayWatch()
        assertEquals(LumeRelayWatch.Beat.ALIVE, watch.beat(waiting = false))
        watch.heard()
        assertEquals(LumeRelayWatch.Beat.ALIVE, watch.beat(waiting = false))
        assertEquals(LumeRelayWatch.Beat.DEAD, watch.beat(waiting = false))
    }

    @Test
    fun aStreamWithoutItsFirstSnapshotIsAskedForAgain() {
        val watch = LumeRelayWatch()
        val beats = listOf(true, true, true, true, false, true).map { waiting -> watch.heard(); watch.beat(waiting) }
        val alive = LumeRelayWatch.Beat.ALIVE
        val again = LumeRelayWatch.Beat.NO_SNAPSHOT
        assertEquals(listOf(alive, again, alive, again, alive, alive), beats)
    }

    @Test
    fun chunkEncodingAndReassemblyHandlesLargeMessages() {
        val huge = """{"kind":"stream_error","code":"large","message":"${"a".repeat(LumeRelayProtocol.CHUNK_BYTES * 2 + 500)}"}"""
        val frames = LumeRelayProtocol.encodeRawFrames(huge.toByteArray(Charsets.UTF_8))
        assertEquals(3, frames.size)

        val pattern = Regex("""\{"kind":"chunk","transferId":"([^"]+)","index":(\d+),"total":(\d+),"data":"([^"]+)"\}""")
        val reassembler = LumeChunkReassembler()
        var joined: ByteArray? = null
        for (frame in frames) {
            val match = pattern.matchEntire(frame.toString(Charsets.UTF_8))
            assertTrue("chunk frame format matches", match != null)
            val (transferId, index, total, data) = match!!.destructured
            joined = reassembler.push(transferId, index.toInt(), total.toInt(), data)
        }
        assertNotNull(joined)
        assertEquals(huge, joined!!.toString(Charsets.UTF_8))

        val capped = LumeChunkReassembler()
        for (i in 0 until LumeRelayProtocol.MAX_PENDING_TRANSFERS) {
            assertNull(capped.push("t$i", 0, 2, "YQ"))
        }
        assertNull(capped.push("overflow", 0, 1, "YQ"))
    }
}
