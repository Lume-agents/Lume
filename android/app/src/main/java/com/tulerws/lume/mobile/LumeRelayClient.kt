package com.tulerws.lume.mobile

import kotlinx.coroutines.delay
import kotlinx.coroutines.withTimeoutOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.net.URI
import java.net.URLEncoder
import java.security.SecureRandom
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong

internal interface LumeRelayListener {
    fun onAuthenticated()
    fun onSnapshot(snapshot: JSONObject, sequence: Long)
    fun onUpdate(snapshot: JSONObject, events: JSONArray?)
    /** [snapshot] is the whole state, with [patch] already in it. */
    fun onPatch(snapshot: JSONObject, patch: JSONObject, events: JSONArray?) {}
    fun onStreamError(code: String, message: String, unauthorized: Boolean, fromRelay: Boolean = false)
    fun onDisconnected(reason: String?)
    fun onNodePresence(online: Boolean) {}
}

internal object LumeRelayProtocol {
    const val SIGNATURE_DOMAIN = "LUME-RELAY-V1"
    const val CHUNK_BYTES = 96 * 1024
    const val MAX_CHUNKS = 300
    const val MAX_PENDING_TRANSFERS = 4
    const val MAX_PENDING_BYTES = 32 * 1024 * 1024
    const val MAX_CHUNK_DECODED_BYTES = CHUNK_BYTES + 1024
    const val CHUNK_TTL_MS = 30_000L
    const val HEARTBEAT_INTERVAL_SEC = 25L
    private val JSON_MEDIA_TYPE = "application/json; charset=utf-8".toMediaType()
    private val random = SecureRandom()

    fun isAllowedRelayUrl(baseUrl: String?): Boolean {
        val trimmed = baseUrl?.trim()?.takeIf(String::isNotEmpty) ?: return false
        val uri = runCatching { URI(trimmed) }.getOrNull() ?: return false
        val scheme = uri.scheme?.lowercase() ?: return false
        val host = uri.host?.trim()?.trim('[', ']')?.lowercase()?.takeIf(String::isNotEmpty) ?: return false
        return when (scheme) {
            "https", "wss" -> true
            "http", "ws" -> host == "localhost" || host == "127.0.0.1" || host == "::1"
            else -> false
        }
    }

    fun websocketUrl(baseUrl: String, room: String): String {
        val trimmed = baseUrl.trim().trimEnd('/')
        require(isAllowedRelayUrl(trimmed)) { "Invalid or insecure Relay URL" }
        val wsBase = when {
            trimmed.startsWith("https://") -> "wss://${trimmed.removePrefix("https://")}"
            trimmed.startsWith("http://") -> "ws://${trimmed.removePrefix("http://")}"
            trimmed.startsWith("wss://") || trimmed.startsWith("ws://") -> trimmed
            else -> throw IllegalArgumentException("Invalid Relay URL")
        }
        val encodedRoom = URLEncoder.encode(room, "UTF-8")
        return "$wsBase/v1/rooms/$encodedRoom/connect"
    }

    fun ensureSeed(credentials: LumeStoredCredentials): Pair<LumeStoredCredentials, ByteArray> {
        val existing = credentials.relaySeed?.let { encoded ->
            runCatching { LumeTransportCrypto.decode(encoded) }
                .getOrNull()
                ?.takeIf { it.size == 32 }
        }
        if (existing != null) return credentials to existing
        val generated = LumeEd25519.generateSeed()
        return credentials.copy(relaySeed = LumeTransportCrypto.encode(generated)) to generated
    }

    fun encodeWireFrames(wire: JSONObject): List<ByteArray> =
        encodeRawFrames(wire.toString().toByteArray(Charsets.UTF_8))

    fun encodeRawFrames(raw: ByteArray): List<ByteArray> {
        if (raw.size <= CHUNK_BYTES) return listOf(raw)
        val total = (raw.size + CHUNK_BYTES - 1) / CHUNK_BYTES
        require(total <= MAX_CHUNKS) { "Message exceeds Relay limit" }
        val transferId = randomB64(9)
        val frames = ArrayList<ByteArray>(total)
        for (index in 0 until total) {
            val start = index * CHUNK_BYTES
            val end = minOf(start + CHUNK_BYTES, raw.size)
            val slice = raw.copyOfRange(start, end)
            val encoded = LumeTransportCrypto.encode(slice)
            val json = """{"kind":"chunk","transferId":"$transferId","index":$index,"total":$total,"data":"$encoded"}"""
            frames.add(json.toByteArray(Charsets.UTF_8))
        }
        return frames
    }

    /**
     * Registers this phone's Ed25519 Relay key with the Desktop over the local LAN gateway.
     * Returns updated credentials with relayUrl/relayRoom if Desktop has Mobile Relay enabled.
     */
    fun registerKeyOverLan(
        client: OkHttpClient,
        credentials: LumeStoredCredentials,
    ): LumeStoredCredentials? {
        if (!credentials.hasGateway) return null
        val (withSeed, seed) = ensureSeed(credentials)
        val publicKeyB64 = LumeTransportCrypto.encode(LumeEd25519.publicKey(seed))
        val requestNonce = randomB64(16)
        val payload = JSONObject()
            .put("method", "POST")
            .put("path", "/api/v1/relay/register")
            .put("body", JSONObject().put("publicKey", publicKeyB64))
            .put("timestamp", System.currentTimeMillis())
            .put("requestNonce", requestNonce)
        val key = LumeTransportCrypto.keyFromToken(withSeed.token)
        val encrypted = LumeTransportCrypto.encrypt(
            key,
            payload.toString(),
            "lume-secure-request-v1",
        )
        val outerBody = JSONObject()
            .put("deviceId", withSeed.deviceId)
            .put("nonce", encrypted.nonce)
            .put("ciphertext", encrypted.ciphertext)
            .toString()
            .toRequestBody(JSON_MEDIA_TYPE)
        val request = Request.Builder()
            .url("${withSeed.gateway}/api/v1/secure")
            .post(outerBody)
            .build()
        client.newCall(request).execute().use { response ->
            if (!response.isSuccessful) return null
            val outer = JSONObject(response.body.string())
            val decrypted = LumeTransportCrypto.decrypt(
                key,
                LumeEncryptedEnvelope(outer.getString("nonce"), outer.getString("ciphertext")),
                "lume-secure-response-v1:$requestNonce",
            )
            val secureResponse = JSONObject(decrypted)
            if (secureResponse.optInt("status", 500) !in 200..299) return null
            val body = secureResponse.optJSONObject("body") ?: return null
            val enabled = body.optBoolean("enabled", false)
            val relayUrl = body.optString("relayUrl").takeIf { isAllowedRelayUrl(it) }
            val relayRoom = body.optString("room").takeIf(String::isNotBlank)
            return if (enabled && relayUrl != null && relayRoom != null) {
                withSeed.copy(relayUrl = relayUrl.trim().trimEnd('/'), relayRoom = relayRoom)
            } else if (!enabled) {
                withSeed.copy(relayUrl = null, relayRoom = null)
            } else {
                withSeed
            }
        }
    }

    internal fun randomB64(bytes: Int): String {
        val value = ByteArray(bytes)
        random.nextBytes(value)
        return LumeTransportCrypto.encode(value)
    }
}

internal class LumeChunkReassembler {
    private data class Transfer(
        val total: Int,
        val parts: Array<ByteArray?>,
        var received: Int = 0,
        var bytes: Int = 0,
        val createdAt: Long = System.currentTimeMillis(),
    )

    private val transfers = HashMap<String, Transfer>()
    private var totalBytes = 0

    @Synchronized
    fun push(transferId: String, index: Int, total: Int, dataB64: String): ByteArray? {
        if (total <= 0 || total > LumeRelayProtocol.MAX_CHUNKS || index < 0 || index >= total) {
            return null
        }
        val now = System.currentTimeMillis()
        val iterator = transfers.entries.iterator()
        while (iterator.hasNext()) {
            val entry = iterator.next()
            if (now - entry.value.createdAt > LumeRelayProtocol.CHUNK_TTL_MS) {
                totalBytes = (totalBytes - entry.value.bytes).coerceAtLeast(0)
                iterator.remove()
            }
        }
        val bytes = runCatching { LumeTransportCrypto.decode(dataB64) }.getOrNull() ?: return null
        if (bytes.size > LumeRelayProtocol.MAX_CHUNK_DECODED_BYTES) return null
        if (totalBytes + bytes.size > LumeRelayProtocol.MAX_PENDING_BYTES) return null
        val transfer = transfers[transferId] ?: run {
            if (transfers.size >= LumeRelayProtocol.MAX_PENDING_TRANSFERS) return null
            Transfer(total, arrayOfNulls(total)).also { transfers[transferId] = it }
        }
        if (transfer.total != total) {
            totalBytes = (totalBytes - transfer.bytes).coerceAtLeast(0)
            transfers.remove(transferId)
            return null
        }
        if (transfer.parts[index] == null) {
            transfer.parts[index] = bytes
            transfer.received += 1
            transfer.bytes += bytes.size
            totalBytes += bytes.size
        }
        if (transfer.received == transfer.total) {
            totalBytes = (totalBytes - transfer.bytes).coerceAtLeast(0)
            transfers.remove(transferId)
            val out = ByteArrayOutputStream(transfer.bytes)
            for (part in transfer.parts) {
                if (part != null) out.write(part)
            }
            return out.toByteArray()
        }
        return null
    }

    @Synchronized
    fun clear() {
        transfers.clear()
        totalBytes = 0
    }
}

/**
 * Tells a connection that works from one that died without a word, as when the phone goes from Wi-Fi to the mobile network:
 * the system may take a quarter of an hour to notice. The Relay answers every ping, so silence between two of them is the end.
 */
internal class LumeRelayWatch {
    enum class Beat { ALIVE, DEAD, NO_SNAPSHOT }

    private var heard = true
    private var waitedForSnapshot = false

    @Synchronized
    fun heard() {
        heard = true
    }

    /** Before each ping. [waiting]: the stream was asked for and its first snapshot has not come. */
    @Synchronized
    fun beat(waiting: Boolean): Beat {
        if (!heard) return Beat.DEAD
        heard = false
        val stuck = waiting && waitedForSnapshot
        waitedForSnapshot = waiting && !stuck
        return if (stuck) Beat.NO_SNAPSHOT else Beat.ALIVE
    }
}

internal class LumeRelayConnection(
    private val client: OkHttpClient,
    private val credentials: LumeStoredCredentials,
    private val seed: ByteArray,
    private val scheduler: ScheduledExecutorService,
    private val listener: LumeRelayListener,
) {
    private data class PendingRequest(
        val requestNonce: String,
        val timeout: ScheduledFuture<*>,
        val onSuccess: (JSONObject) -> Unit,
        val onFailure: (Int, String, String?) -> Unit,
    )

    private val transportKey = LumeTransportCrypto.keyFromToken(credentials.token)
    private val publicKeyBytes: ByteArray by lazy { LumeEd25519.publicKey(seed) }
    private val publicKeyB64: String by lazy { LumeTransportCrypto.encode(publicKeyBytes) }
    private val reassembler = LumeChunkReassembler()
    private val watch = LumeRelayWatch()
    private val pending = ConcurrentHashMap<String, PendingRequest>()
    private val msgCounter = AtomicLong(1)
    private val closed = AtomicBoolean(false)
    private val authenticated = AtomicBoolean(false)
    private val messagesHeard = AtomicLong(0)

    @Volatile
    private var webSocket: WebSocket? = null

    @Volatile
    private var heartbeatFuture: ScheduledFuture<*>? = null

    @Volatile
    private var streamNonce: String? = null

    @Volatile
    private var receivedSequence = 0L

    /** What this stream has brought so far and the message it is from: what the next patch builds on. */
    @Volatile
    private var streamSnapshot: JSONObject? = null

    @Volatile
    private var streamSnapshotSequence = 0L

    val isAuthenticated: Boolean
        get() = !closed.get() && authenticated.get() && webSocket != null

    /** Someone waits for an answer that closing this connection would lose. */
    val hasPendingRequests: Boolean
        get() = pending.isNotEmpty()

    /** Pings the Relay and tells whether anything came back in time. */
    suspend fun answers(timeoutMs: Long): Boolean {
        val ws = webSocket ?: return false
        val before = messagesHeard.get()
        if (!runCatching { ws.send("ping") }.getOrDefault(false)) return false
        return withTimeoutOrNull(timeoutMs) {
            while (messagesHeard.get() == before) delay(25)
            true
        } ?: false
    }

    fun connect() {
        val relayUrl = credentials.relayUrl ?: throw IllegalStateException("Relay URL missing")
        val room = credentials.relayRoom ?: throw IllegalStateException("Relay room missing")
        val request = Request.Builder()
            .url(LumeRelayProtocol.websocketUrl(relayUrl, room))
            .build()
        webSocket = client.newWebSocket(request, socketListener(room))
    }

    fun sendSecureRequest(
        method: String,
        path: String,
        body: JSONObject,
        timeoutMs: Long = 20_000L,
        onSuccess: (JSONObject) -> Unit,
        onFailure: (Int, String, String?) -> Unit,
    ) {
        if (!isAuthenticated) {
            onFailure(0, "Relay is not connected.", null)
            return
        }
        val requestId = LumeRelayProtocol.randomB64(9)
        val requestNonce = LumeRelayProtocol.randomB64(16)
        val payload = JSONObject()
            .put("method", method)
            .put("path", path)
            .put("body", body)
            .put("timestamp", System.currentTimeMillis())
            .put("requestNonce", requestNonce)
        val encrypted = LumeTransportCrypto.encrypt(
            transportKey,
            payload.toString(),
            "lume-secure-request-v1",
        )
        val timeout = scheduler.schedule(
            {
                pending.remove(requestId)?.onFailure?.invoke(504, "Relay request timed out.", "timeout")
            },
            timeoutMs,
            TimeUnit.MILLISECONDS,
        )
        pending[requestId] = PendingRequest(requestNonce, timeout, onSuccess, onFailure)

        val wire = JSONObject()
            .put("kind", "secure_request")
            .put("requestId", requestId)
            .put("deviceId", credentials.deviceId)
            .put("nonce", encrypted.nonce)
            .put("ciphertext", encrypted.ciphertext)
        if (!sendWire(wire)) {
            pending.remove(requestId)?.let {
                it.timeout.cancel(false)
                it.onFailure(0, "Could not send request over Relay.", "send_failed")
            }
        }
    }

    fun close() {
        if (!closed.compareAndSet(false, true)) return
        authenticated.set(false)
        heartbeatFuture?.cancel(false)
        heartbeatFuture = null
        val ws = webSocket
        webSocket = null
        if (ws != null) {
            streamNonce?.let { nonce ->
                runCatching { sendWireOn(ws, JSONObject().put("kind", "stream_close").put("streamNonce", nonce)) }
            }
            ws.close(1000, "Lume Mobile closed Relay")
        }
        failPending("Relay connection closed.")
        reassembler.clear()
    }

    private fun socketListener(room: String) = object : WebSocketListener() {
        override fun onMessage(webSocket: WebSocket, text: String) {
            watch.heard()
            messagesHeard.incrementAndGet()
            if (closed.get() || text == "pong") return
            runCatching { handleRelayFrame(webSocket, room, text) }
        }

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
            webSocket.close(1000, null)
        }

        override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
            handleDisconnect(reason.ifBlank { null })
        }

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
            handleDisconnect(t.message)
        }
    }

    private fun handleRelayFrame(ws: WebSocket, room: String, text: String) {
        val frame = JSONObject(text)
        when (frame.optString("t")) {
            "challenge" -> {
                val nonce = frame.getString("nonce")
                val message = "${LumeRelayProtocol.SIGNATURE_DOMAIN}\n$room\n$nonce\nclient"
                    .toByteArray(Charsets.UTF_8)
                val sig = LumeEd25519.sign(message, seed, publicKeyBytes)
                val hello = JSONObject()
                    .put("t", "hello")
                    .put("role", "client")
                    .put("publicKey", publicKeyB64)
                    .put("signature", LumeTransportCrypto.encode(sig))
                ws.send(hello.toString())
            }

            "ready" -> {
                val nodeOnline = if (frame.has("nodeOnline")) frame.optBoolean("nodeOnline", true) else true
                if (frame.has("nodeOnline")) {
                    listener.onNodePresence(nodeOnline)
                }
                startHeartbeat(ws)
                if (nodeOnline) {
                    sendStreamAuth(ws)
                }
            }

            "presence" -> {
                if (frame.optString("role") == "node") {
                    val online = frame.optBoolean("online", false)
                    listener.onNodePresence(online)
                    if (online) {
                        sendStreamAuth(ws)
                    }
                }
            }

            "error" -> {
                val code = frame.optString("code", "relay_error")
                val message = "Relay rejected connection ($code)."
                listener.onStreamError(code, message, unauthorized = false, fromRelay = true)
                ws.close(1000, "Relay error")
                handleDisconnect(message)
            }

            "msg" -> {
                val encoded = frame.optString("c")
                if (encoded.isBlank()) return
                val bytes = LumeTransportCrypto.decode(encoded)
                var wire = JSONObject(bytes.toString(Charsets.UTF_8))
                if (wire.optString("kind") == "chunk") {
                    val joined = reassembler.push(
                        wire.getString("transferId"),
                        wire.getInt("index"),
                        wire.getInt("total"),
                        wire.getString("data"),
                    ) ?: return
                    wire = JSONObject(joined.toString(Charsets.UTF_8))
                }
                handleWireMessage(wire)
            }
        }
    }

    private fun sendStreamAuth(ws: WebSocket) {
        val activeStreamNonce = LumeRelayProtocol.randomB64(18)
        val requestNonce = LumeRelayProtocol.randomB64(16)
        streamNonce = activeStreamNonce
        receivedSequence = 0L
        streamSnapshot = null
        val payload = JSONObject()
            .put("timestamp", System.currentTimeMillis())
            .put("requestNonce", requestNonce)
            .put("streamNonce", activeStreamNonce)
            .put("patches", true)
        val encrypted = LumeTransportCrypto.encrypt(
            transportKey,
            payload.toString(),
            "lume-stream-auth-v1",
        )
        val wire = JSONObject()
            .put("kind", "stream_auth")
            .put("deviceId", credentials.deviceId)
            .put("nonce", encrypted.nonce)
            .put("ciphertext", encrypted.ciphertext)
        sendWireOn(ws, wire)
    }

    private fun handleWireMessage(wire: JSONObject) {
        when (wire.optString("kind")) {
            "secure_response" -> {
                val requestId = wire.optString("requestId")
                val pendingReq = pending.remove(requestId) ?: return
                pendingReq.timeout.cancel(false)
                val status = wire.optInt("status", 500)
                val nonce = wire.optString("nonce")
                val ciphertext = wire.optString("ciphertext")
                if (status !in 200..299 || nonce.isBlank() || ciphertext.isBlank()) {
                    val errorObj = wire.optJSONObject("error")
                    val code = errorObj?.optString("code")?.takeIf(String::isNotBlank)
                    val msg = errorObj?.optString("message")?.takeIf(String::isNotBlank)
                        ?: "Lume returned $status."
                    pendingReq.onFailure(status, msg, code)
                    return
                }
                runCatching {
                    val decrypted = LumeTransportCrypto.decrypt(
                        transportKey,
                        LumeEncryptedEnvelope(nonce, ciphertext),
                        "lume-secure-response-v1:${pendingReq.requestNonce}",
                    )
                    val secureResponse = JSONObject(decrypted)
                    val innerStatus = secureResponse.optInt("status", 500)
                    val responseBody = secureResponse.optJSONObject("body") ?: JSONObject()
                    if (innerStatus !in 200..299) {
                        val errorObj = responseBody.optJSONObject("error")
                        val code = errorObj?.optString("code")?.takeIf(String::isNotBlank)
                        val msg = errorObj?.optString("message")?.takeIf(String::isNotBlank)
                            ?: "Lume returned $innerStatus."
                        pendingReq.onFailure(innerStatus, msg, code)
                    } else {
                        pendingReq.onSuccess(responseBody)
                    }
                }.onFailure {
                    pendingReq.onFailure(500, "The Lume Relay response was invalid.", "invalid_response")
                }
            }

            "stream_error" -> {
                val code = wire.optString("code", "stream_error")
                val message = wire.optString("message", "Relay stream error.")
                listener.onStreamError(code, message, code == "unauthorized", fromRelay = false)
            }

            "stream_message" -> {
                val sequence = wire.optLong("sequence", 0L)
                val activeNonce = streamNonce ?: return
                if (sequence <= receivedSequence) return
                val decoded = LumeTransportCrypto.decrypt(
                    transportKey,
                    LumeEncryptedEnvelope(wire.getString("nonce"), wire.getString("ciphertext")),
                    "lume-stream-message-v1:$activeNonce:$sequence",
                )
                val message = JSONObject(decoded)
                if (sequence <= receivedSequence) return
                receivedSequence = sequence
                when (message.optString("type")) {
                    "hello" -> {
                        authenticated.set(true)
                        listener.onAuthenticated()
                    }
                    "snapshot" -> {
                        val snapshot = message.getJSONObject("snapshot")
                        streamSnapshot = snapshot
                        streamSnapshotSequence = sequence
                        listener.onSnapshot(snapshot, message.optLong("sequence", 0L))
                    }
                    "patch" -> {
                        val patch = message.getJSONObject("patch")
                        val next = streamSnapshot
                            ?.takeIf { patch.optLong("base") == streamSnapshotSequence }
                            ?.let { LumeSnapshotPatch.apply(it, patch) }
                        if (next == null) {
                            // A message was lost on the way: the stream starts over with a whole snapshot.
                            webSocket?.let(::sendStreamAuth)
                            return
                        }
                        streamSnapshot = next
                        streamSnapshotSequence = sequence
                        listener.onPatch(next, patch, message.optJSONArray("events"))
                    }
                    "update" -> {
                        listener.onUpdate(
                            message.getJSONObject("snapshot"),
                            message.optJSONArray("events"),
                        )
                    }
                    "error" -> {
                        listener.onStreamError(
                            message.optString("code", "stream_error"),
                            message.optString("message", "The live stream reported an error."),
                            false,
                        )
                    }
                }
            }
        }
    }

    private fun startHeartbeat(ws: WebSocket) {
        heartbeatFuture?.cancel(false)
        heartbeatFuture = scheduler.scheduleWithFixedDelay(
            {
                if (!closed.get()) {
                    when (watch.beat(waiting = streamNonce != null && streamSnapshot == null)) {
                        LumeRelayWatch.Beat.DEAD -> {
                            ws.cancel()
                            handleDisconnect("The Relay stopped answering.")
                            return@scheduleWithFixedDelay
                        }
                        LumeRelayWatch.Beat.NO_SNAPSHOT -> runCatching { sendStreamAuth(ws) }
                        LumeRelayWatch.Beat.ALIVE -> Unit
                    }
                    runCatching { ws.send("ping") }
                }
            },
            LumeRelayProtocol.HEARTBEAT_INTERVAL_SEC,
            LumeRelayProtocol.HEARTBEAT_INTERVAL_SEC,
            TimeUnit.SECONDS,
        )
    }

    private fun sendWire(wire: JSONObject): Boolean {
        val ws = webSocket ?: return false
        return sendWireOn(ws, wire)
    }

    private fun sendWireOn(ws: WebSocket, wire: JSONObject): Boolean {
        val frames = runCatching { LumeRelayProtocol.encodeWireFrames(wire) }.getOrNull() ?: return false
        for (frame in frames) {
            val envelope = JSONObject()
                .put("t", "msg")
                .put("id", "a${msgCounter.getAndIncrement()}")
                .put("c", LumeTransportCrypto.encode(frame))
            if (!ws.send(envelope.toString())) return false
        }
        return true
    }

    private fun handleDisconnect(reason: String?) {
        if (!closed.compareAndSet(false, true)) return
        authenticated.set(false)
        heartbeatFuture?.cancel(false)
        heartbeatFuture = null
        webSocket = null
        failPending(reason ?: "Relay disconnected.")
        reassembler.clear()
        listener.onDisconnected(reason)
    }

    private fun failPending(message: String) {
        val keys = pending.keys.toList()
        for (key in keys) {
            pending.remove(key)?.let {
                it.timeout.cancel(false)
                it.onFailure(0, message, "disconnected")
            }
        }
    }
}
