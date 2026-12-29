package com.tulerws.lume.mobile

import android.content.Context
import android.content.ContextWrapper
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import mockwebserver3.Dispatcher
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import mockwebserver3.RecordedRequest
import okhttp3.OkHttpClient
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger

/** Coming back to the app, with a computer and a Relay of the test's own: how long until the phone is connected, and where. */
class LumeReconnectTest {
    private val token = "token"
    private val key = LumeTransportCrypto.keyFromToken(token)
    private val scheduler = Executors.newSingleThreadScheduledExecutor()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val client = OkHttpClient.Builder().connectTimeout(6, TimeUnit.SECONDS).build()

    @Volatile private var lanAnswers = true
    @Volatile private var relayAnswers = true
    private val lanStreams = AtomicInteger()
    private val relayStreams = AtomicInteger()

    private val lan = MockWebServer().apply {
        dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest): MockResponse {
                if (!lanAnswers) return MockResponse.Builder().headersDelay(20, TimeUnit.SECONDS).build()
                if (request.target.endsWith("/ws")) return MockResponse.Builder().webSocketUpgrade(computer).build()
                val outer = JSONObject(request.body!!.utf8())
                val asked = decrypt(outer, "lume-secure-request-v1")
                val answer = JSONObject().put("status", 200).put("body", JSONObject().put("id", "phone"))
                val sealed = LumeTransportCrypto.encrypt(key, answer.toString(), "lume-secure-response-v1:${asked.getString("requestNonce")}")
                return MockResponse.Builder().body(JSONObject().put("nonce", sealed.nonce).put("ciphertext", sealed.ciphertext).toString()).build()
            }
        }
        start()
    }
    private val relay = MockWebServer().apply {
        dispatcher = object : Dispatcher() {
            override fun dispatch(request: RecordedRequest) = MockResponse.Builder().webSocketUpgrade(room).build()
        }
        start()
    }

    private val computer = object : WebSocketListener() {
        override fun onMessage(webSocket: WebSocket, text: String) {
            lanStreams.incrementAndGet()
            val nonce = decrypt(JSONObject(text), "lume-stream-auth-v1").getString("streamNonce")
            for ((index, message) in greeting().withIndex()) {
                webSocket.send(sealed(message, nonce, index + 1L).put("type", "secure_message").toString())
            }
        }
    }
    private val room = object : WebSocketListener() {
        override fun onOpen(webSocket: WebSocket, response: Response) {
            webSocket.send(JSONObject().put("t", "challenge").put("nonce", "nonce").toString())
        }

        override fun onMessage(webSocket: WebSocket, text: String) {
            if (!relayAnswers) return
            if (text == "ping") {
                webSocket.send("pong")
                return
            }
            val frame = JSONObject(text)
            if (frame.getString("t") == "hello") {
                webSocket.send(JSONObject().put("t", "ready").put("nodeOnline", true).toString())
                return
            }
            val wire = JSONObject(LumeTransportCrypto.decode(frame.getString("c")).toString(Charsets.UTF_8))
            if (wire.getString("kind") != "stream_auth") return
            relayStreams.incrementAndGet()
            val nonce = decrypt(wire, "lume-stream-auth-v1").getString("streamNonce")
            for ((index, message) in greeting().withIndex()) {
                val sent = sealed(message, nonce, index + 1L).put("kind", "stream_message").toString()
                webSocket.send(JSONObject().put("t", "msg").put("c", LumeTransportCrypto.encode(sent.toByteArray())).toString())
            }
        }
    }

    private fun greeting() = listOf(
        JSONObject().put("type", "hello"),
        JSONObject().put("type", "snapshot").put("sequence", 1).put("snapshot", JSONObject().put("sessions", JSONArray())),
    )

    private fun sealed(message: JSONObject, nonce: String, sequence: Long): JSONObject {
        val envelope = LumeTransportCrypto.encrypt(key, message.toString(), "lume-stream-message-v1:$nonce:$sequence")
        return JSONObject().put("sequence", sequence).put("nonce", envelope.nonce).put("ciphertext", envelope.ciphertext)
    }

    private fun decrypt(outer: JSONObject, context: String) = JSONObject(
        LumeTransportCrypto.decrypt(key, LumeEncryptedEnvelope(outer.getString("nonce"), outer.getString("ciphertext")), context),
    )

    /** Android's own classes do nothing here: without an answer from them, the phone counts as on a local network. */
    private inline fun <reified T> hollow(): T {
        val unsafe = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe").apply { isAccessible = true }.get(null)
        return unsafe.javaClass.getMethod("allocateInstance", Class::class.java).invoke(unsafe, T::class.java) as T
    }

    private val peer = LumePeerConnection(
        context = hollow<ContextWrapper>() as Context,
        initialCredentials = LumeStoredCredentials(
            gateway = "http://127.0.0.1:${lan.port}",
            desktopId = null,
            deviceId = "phone",
            token = token,
            relayUrl = "http://127.0.0.1:${relay.port}",
            relayRoom = "room-of-the-test",
        ),
        client = client,
        relayClient = client,
        scheduler = scheduler,
        scope = scope,
        discovery = hollow(),
        syncRelayOverLanOnHello = false,
        listener = object : LumePeerListener {
            override fun onStateChanged(peer: LumePeerConnection, state: String, transport: String, reason: String?, attempt: Int, retryInMs: Long?) = Unit
            override fun onSnapshot(peer: LumePeerConnection, snapshot: JSONObject, sequence: Long) = Unit
            override fun onUpdate(peer: LumePeerConnection, snapshot: JSONObject, events: JSONArray?) = Unit
            override fun onPatch(peer: LumePeerConnection, patch: JSONObject, state: LumeSnapshotState, events: JSONArray?) = Unit
            override fun onStreamError(peer: LumePeerConnection, code: String, message: String, retryable: Boolean) = Unit
            override fun onDeviceRevoked(peer: LumePeerConnection) = Unit
            override fun onCredentialsUpdated(peer: LumePeerConnection, updated: LumeStoredCredentials) = Unit
        },
    )

    @After
    fun close() {
        peer.close()
        scope.cancel()
        scheduler.shutdownNow()
        client.dispatcher.cancelAll()
        client.dispatcher.executorService.shutdown()
        // A server closing in the middle of a silence it was told to keep complains, and no test is about that.
        runCatching { lan.close() }
        runCatching { relay.close() }
    }

    private fun connected(transport: String) =
        peer.connectionState == "connected" && peer.activeTransport == transport && peer.latestSnapshot != null

    /** Waits for [done] and returns how long it took, in milliseconds. */
    private fun waitFor(what: String, limitMs: Long, done: () -> Boolean): Long {
        val started = System.nanoTime()
        while (!done()) {
            val waited = (System.nanoTime() - started) / 1_000_000
            assertTrue("$what: ${peer.connectionState} by ${peer.activeTransport} after $waited ms", waited < limitMs)
            Thread.sleep(10)
        }
        return (System.nanoTime() - started) / 1_000_000
    }

    @Test
    fun aComputerInTheSameNetworkIsReachedWithoutTheRelay() {
        peer.start()
        waitFor("the local network", 2_000) { connected("lan") }
        Thread.sleep(900)
        assertTrue(connected("lan"))
        assertEquals(0, relayStreams.get())
    }

    @Test
    fun theRelayTakesOverFromASilentNetworkAndGivesItBack() {
        lanAnswers = false
        peer.start()
        waitFor("the Relay", 2_500) { connected("relay") }

        // Coming back while the network is still silent does not wait for it again.
        peer.close()
        peer.start()
        val again = waitFor("the Relay again", 2_500) { connected("relay") }
        assertTrue("no head start for a network that just failed: $again ms", again < 550)

        // The probe of this connection may already wait on the silent network; the next one finds it well.
        lanAnswers = true
        peer.close()
        peer.start()
        waitFor("the Relay once more", 2_500) { connected("relay") }
        waitFor("back to the local network", 14_000) { connected("lan") }
        assertTrue(lanStreams.get() > 0)
    }

    @Test
    fun aConnectionThatWorksIsKeptAndADeadOneIsReplaced() {
        lanAnswers = false
        peer.start()
        waitFor("the Relay", 2_500) { connected("relay") }
        val before = peer.snapshotState.revision
        peer.checkAlive()
        Thread.sleep(400)
        assertTrue(connected("relay"))
        assertEquals(before, peer.snapshotState.revision)

        relayAnswers = false
        peer.checkAlive()
        waitFor("the dead connection is dropped", 2_500) { peer.connectionState != "connected" }
        relayAnswers = true
        waitFor("another one", 20_000) { connected("relay") && peer.snapshotState.revision > before }
    }
}
