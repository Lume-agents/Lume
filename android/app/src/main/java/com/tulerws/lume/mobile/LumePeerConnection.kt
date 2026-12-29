package com.tulerws.lume.mobile

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import okhttp3.Call
import okhttp3.Callback
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import org.json.JSONArray
import org.json.JSONObject
import java.net.URI
import java.security.SecureRandom
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resume
import kotlin.math.min

internal interface LumePeerListener {
    fun onStateChanged(
        peer: LumePeerConnection,
        state: String,
        transport: String,
        reason: String? = null,
        attempt: Int = 0,
        retryInMs: Long? = null,
    )

    fun onSnapshot(peer: LumePeerConnection, snapshot: JSONObject, sequence: Long)

    fun onUpdate(peer: LumePeerConnection, snapshot: JSONObject, events: JSONArray?)

    /** [patch] took the peer's snapshot from the revision before to [state]. */
    fun onPatch(peer: LumePeerConnection, patch: JSONObject, state: LumeSnapshotState, events: JSONArray?)

    fun onStreamError(
        peer: LumePeerConnection,
        code: String,
        message: String,
        retryable: Boolean,
    )

    fun onDeviceRevoked(peer: LumePeerConnection)

    fun onCredentialsUpdated(peer: LumePeerConnection, updated: LumeStoredCredentials)

    fun onNodePresence(peer: LumePeerConnection, online: Boolean) {}
}

internal class LumePeerConnection(
    private val context: Context,
    initialCredentials: LumeStoredCredentials,
    private val client: OkHttpClient,
    private val relayClient: OkHttpClient,
    private val scheduler: ScheduledExecutorService,
    private val scope: CoroutineScope,
    private val discovery: LumeDiscovery,
    private val listener: LumePeerListener,
    private val syncRelayOverLanOnHello: Boolean = true,
) {
    private val lock = Any()
    private val random = SecureRandom()

    val id: String = initialCredentials.id

    @Volatile
    var credentials: LumeStoredCredentials = initialCredentials
        private set

    @Volatile
    var connectionState: String = "disconnected"
        private set

    @Volatile
    var activeTransport: String = if (initialCredentials.hasRelay && !initialCredentials.hasGateway) "relay" else "lan"
        private set

    /** Revisions start at the clock, so those of a new connection are never behind an earlier one's. */
    @Volatile
    var snapshotState = LumeSnapshotState(null, System.currentTimeMillis())
        private set

    val latestSnapshot: JSONObject?
        get() = snapshotState.snapshot

    @Volatile
    var reconnectAttempt: Int = 0
        private set

    private var socket: WebSocket? = null
    private var relayConnection: LumeRelayConnection? = null
    private var reconnectFuture: ScheduledFuture<*>? = null
    private var generation = 0L
    private var streamNonce: String? = null
    private var receivedSequence = 0L
    private var streamSnapshot: JSONObject? = null
    private var streamSnapshotSequence = 0L
    private var discoveryInProgress = false
    private var lastDiscoveryAt = 0L
    private var relaySyncDoneForGeneration = -1L
    private var headStartFuture: ScheduledFuture<*>? = null
    private var lanReturnInProgress = false
    private var lastLanReturnAt = 0L
    private var lanCheckedForGeneration = -1L

    /** The local network let the last connection down, so the next one goes through the Relay without waiting for it. */
    @Volatile
    private var lanMissed = false

    fun displayName(): String {
        val explicit = credentials.name?.trim().orEmpty()
        if (explicit.isNotEmpty()) return explicit
        val gateway = credentials.gateway.trim()
        if (gateway.startsWith("http")) {
            val host = runCatching { URI(gateway).host }.getOrNull()?.trim().orEmpty()
            if (host.isNotEmpty() && host != "127.0.0.1" && host != "localhost") return "PC ($host)"
        }
        val room = credentials.relayRoom?.trim().orEmpty()
        if (room.length >= 6) return "PC ${room.take(6).uppercase()}"
        return "Lume"
    }

    fun seedSnapshot(snapshot: JSONObject) {
        if (latestSnapshot == null) advance(snapshot)
    }

    private fun advance(snapshot: JSONObject?): LumeSnapshotState = synchronized(lock) {
        LumeSnapshotState(snapshot, snapshotState.revision + 1).also { snapshotState = it }
    }

    fun updateCredentials(next: LumeStoredCredentials) {
        synchronized(lock) {
            credentials = next
        }
    }

    fun start(preferRelay: Boolean = !credentials.hasGateway) {
        val nextGeneration: Long
        val config: LumeStoredCredentials
        synchronized(lock) {
            if (connectionState in setOf("connecting", "authenticating", "connected")) return
            generation += 1
            nextGeneration = generation
            config = credentials
            reconnectAttempt = 0
            reconnectFuture?.cancel(false)
            reconnectFuture = null
            streamNonce = null
            receivedSequence = 0
            discoveryInProgress = false
            socket?.cancel()
            socket = null
            relayConnection?.close()
            relayConnection = null
            connectionState = "connecting"
        }
        LumeConnectionRegistry.register(this)
        listener.onStateChanged(this, "connecting", activeTransport)
        openConnection(config, nextGeneration, preferRelay = preferRelay || lanMissed)
        giveLanHeadStart(config, nextGeneration)
    }

    /**
     * The local network goes first, but a computer that changed address or cannot be reached there says nothing for
     * seconds: the Relay takes over when it takes longer than a moment. The way back is [checkLanSoon].
     */
    private fun giveLanHeadStart(config: LumeStoredCredentials, activeGeneration: Long) {
        if (!config.hasRelay) return
        synchronized(lock) {
            if (!isCurrentLocked(config, activeGeneration) || activeTransport != "lan") return
            headStartFuture?.cancel(false)
            headStartFuture = scheduler.schedule(
                {
                    val nextGeneration: Long
                    synchronized(lock) {
                        if (
                            !isCurrentLocked(config, activeGeneration) ||
                            activeTransport != "lan" ||
                            connectionState != "connecting"
                        ) {
                            return@schedule
                        }
                        lanMissed = true
                        // What the abandoned socket still says belongs to the generation before.
                        generation += 1
                        nextGeneration = generation
                    }
                    openRelayConnection(config, nextGeneration)
                },
                LAN_HEAD_START_MS,
                TimeUnit.MILLISECONDS,
            )
        }
    }

    /**
     * A phone that slept may hold a connection that died without a word. Checks it, and opens another when there is no
     * answer. One that works is kept, with everything it already brought.
     */
    fun checkAlive() {
        val config = credentials
        val activeGeneration: Long
        val relay: LumeRelayConnection?
        synchronized(lock) {
            if (connectionState != "connected") return
            activeGeneration = generation
            relay = relayConnection.takeIf { activeTransport == "relay" }
        }
        scope.launch {
            val alive = if (relay != null) {
                relay.answers(ALIVE_TIMEOUT_MS)
            } else {
                runCatching {
                    LumeGatewayProbe.authenticate(client, config, config.gateway, ALIVE_TIMEOUT_MS)
                }.getOrDefault(false)
            }
            if (alive) {
                if (relay != null) maybeReturnToLan()
                return@launch
            }
            synchronized(lock) {
                if (!isCurrentLocked(config, activeGeneration) || connectionState != "connected") return@launch
                if (relay == null) lanMissed = true
                connectionState = "disconnected"
            }
            start(preferRelay = !config.hasGateway)
        }
    }

    fun close(reason: String = "Lume Mobile disconnected") {
        synchronized(lock) {
            generation += 1
            reconnectFuture?.cancel(false)
            reconnectFuture = null
            headStartFuture?.cancel(false)
            headStartFuture = null
            socket?.close(1000, reason)
            socket = null
            relayConnection?.close()
            relayConnection = null
            streamNonce = null
            receivedSequence = 0
            reconnectAttempt = 0
            discoveryInProgress = false
            lastDiscoveryAt = 0
            connectionState = "disconnected"
        }
        LumeConnectionRegistry.unregister(this)
    }

    /** Once per Relay connection, for the ones the local network lost by being slow or by a new address. */
    private fun checkLanSoon(activeGeneration: Long, delayMs: Long) {
        synchronized(lock) {
            if (lanCheckedForGeneration == activeGeneration) return
            lanCheckedForGeneration = activeGeneration
            // A network that answers the check but drops the connection would send it back and forth.
            if (lastLanReturnAt > 0 && System.currentTimeMillis() - lastLanReturnAt < LAN_RETURN_INTERVAL_MS) return
        }
        scope.launch {
            delay(delayMs)
            if (synchronized(lock) { generation == activeGeneration }) maybeReturnToLan()
        }
    }

    /** From the Relay back to the local network, when the computer answers there, at its old address or at a new one. */
    fun maybeReturnToLan() {
        val config = credentials
        if (!config.hasGateway || !isLocalNetworkAvailable()) return
        val relay: LumeRelayConnection
        val activeGeneration: Long
        synchronized(lock) {
            if (lanReturnInProgress || activeTransport != "relay") return
            relay = relayConnection ?: return
            activeGeneration = generation
            lanReturnInProgress = true
        }
        scope.launch {
            try {
                returnToLan(config, relay, activeGeneration)
            } finally {
                synchronized(lock) { lanReturnInProgress = false }
            }
        }
    }

    private suspend fun returnToLan(
        config: LumeStoredCredentials,
        relay: LumeRelayConnection,
        activeGeneration: Long,
    ) {
        val gateway = reachableGateway(config) ?: return
        // A prompt on its way through the Relay gets its answer first.
        withTimeoutOrNull(PENDING_REQUESTS_WAIT_MS) {
            while (relay.hasPendingRequests) delay(50)
        } ?: return
        val nextGeneration: Long
        val current: LumeStoredCredentials
        synchronized(lock) {
            if (!isCurrentLocked(config, activeGeneration) || activeTransport != "relay") return
            current = if (gateway == credentials.gateway) credentials else credentials.copy(gateway = gateway)
            credentials = current
            generation += 1
            nextGeneration = generation
            reconnectAttempt = 0
            reconnectFuture?.cancel(false)
            reconnectFuture = null
            discoveryInProgress = false
            relayConnection?.close()
            relayConnection = null
            streamNonce = null
            receivedSequence = 0
            activeTransport = "lan"
            lastLanReturnAt = System.currentTimeMillis()
        }
        if (gateway != config.gateway) listener.onCredentialsUpdated(this, current)
        openSocket(current, nextGeneration)
        giveLanHeadStart(current, nextGeneration)
    }

    private suspend fun reachableGateway(config: LumeStoredCredentials): String? {
        fun answers(candidate: LumeStoredCredentials) = runCatching {
            LumeGatewayProbe.authenticate(client, candidate, candidate.gateway)
        }.getOrDefault(false)
        if (answers(config)) return config.gateway
        val desktopId = config.desktopId ?: return null
        synchronized(lock) {
            val now = System.currentTimeMillis()
            if (discoveryInProgress || now - lastDiscoveryAt < DISCOVERY_INTERVAL_MS) return null
            lastDiscoveryAt = now
        }
        val found = runCatching { discovery.findGateway(desktopId) }.getOrNull() ?: return null
        return found.takeIf { it != config.gateway && answers(config.copy(gateway = it)) }
    }

    fun sendSecureRequest(
        method: String,
        path: String,
        requestBody: JSONObject,
        onSuccess: (JSONObject) -> Unit,
        onFailure: (Int, String, String?) -> Unit,
    ) {
        val config = credentials
        val activeRelay = synchronized(lock) { relayConnection }
        val preferRelay = (activeRelay != null && activeRelay.isAuthenticated) ||
            !config.hasGateway ||
            (config.hasRelay && !isLocalNetworkAvailable())
        if (preferRelay) {
            if (activeRelay != null && activeRelay.isAuthenticated) {
                activeRelay.sendSecureRequest(
                    method = method,
                    path = path,
                    body = requestBody,
                    onSuccess = onSuccess,
                    onFailure = { status, message, code ->
                        if (status == 401 && code in PERMANENT_AUTH_ERROR_CODES) {
                            handleRevoked(config, generation)
                        }
                        onFailure(status, message, code)
                    },
                )
                return
            }
            scope.launch {
                val deadline = System.currentTimeMillis() + 7_500L
                while (System.currentTimeMillis() < deadline) {
                    val ready = synchronized(lock) { relayConnection }
                    if (ready != null && ready.isAuthenticated) {
                        ready.sendSecureRequest(
                            method = method,
                            path = path,
                            body = requestBody,
                            onSuccess = onSuccess,
                            onFailure = { status, message, code ->
                                if (status == 401 && code in PERMANENT_AUTH_ERROR_CODES) {
                                    handleRevoked(config, generation)
                                }
                                onFailure(status, message, code)
                            },
                        )
                        return@launch
                    }
                    if (credentials.deviceId != config.deviceId) break
                    delay(80)
                }
                val stillConnecting = connectionState in setOf("connecting", "authenticating", "reconnecting")
                onFailure(
                    503,
                    if (stillConnecting) "Still connecting via Relay…" else "Relay is not connected yet.",
                    if (stillConnecting) "RELAY_CONNECTING" else "REQUEST_FAILED",
                )
            }
            return
        }
        sendLanSecureHttp(
            client = client,
            config = config,
            method = method,
            path = path,
            requestBody = requestBody,
            onSuccess = onSuccess,
            onFailure = { status, message, code, isNetworkError ->
                if (status == 401 && code in PERMANENT_AUTH_ERROR_CODES) {
                    handleRevoked(config, generation)
                    onFailure(status, message, code)
                    return@sendLanSecureHttp
                }
                val fallbackRelay = synchronized(lock) { relayConnection }
                if (isNetworkError && fallbackRelay != null && fallbackRelay.isAuthenticated) {
                    fallbackRelay.sendSecureRequest(
                        method = method,
                        path = path,
                        body = requestBody,
                        onSuccess = onSuccess,
                        onFailure = onFailure,
                    )
                } else {
                    onFailure(status, message, code)
                }
            },
        )
    }

    private fun openConnection(
        config: LumeStoredCredentials,
        activeGeneration: Long,
        preferRelay: Boolean = false,
    ) {
        if (!isCurrent(config, activeGeneration)) return
        val shouldUseRelay = config.hasRelay && (preferRelay || !config.hasGateway || !isLocalNetworkAvailable())
        if (shouldUseRelay) {
            openRelayConnection(config, activeGeneration)
        } else if (config.hasGateway) {
            openSocket(config, activeGeneration)
        } else {
            scheduleReconnect(config, activeGeneration, "No gateway or Relay configured.", fromRelay = preferRelay)
        }
    }

    private fun openSocket(config: LumeStoredCredentials, activeGeneration: Long) {
        if (!isCurrent(config, activeGeneration)) return
        synchronized(lock) {
            relayConnection?.close()
            relayConnection = null
            activeTransport = "lan"
        }
        setState("connecting")
        try {
            val request = Request.Builder()
                .url(realtimeUrl(config.gateway))
                .header("Sec-WebSocket-Protocol", REALTIME_SUBPROTOCOL)
                .build()
            socket = client.newWebSocket(request, socketListener(config, activeGeneration))
        } catch (error: Exception) {
            scheduleReconnect(config, activeGeneration, error.message, fromRelay = false)
        }
    }

    private fun openRelayConnection(config: LumeStoredCredentials, activeGeneration: Long) {
        if (!isCurrent(config, activeGeneration)) return
        if (!config.hasRelay) {
            scheduleReconnect(config, activeGeneration, "Relay is not configured.", fromRelay = true)
            return
        }
        val (withSeed, seed) = LumeRelayProtocol.ensureSeed(config)
        if (withSeed != config) {
            synchronized(lock) {
                if (isCurrentLocked(config, activeGeneration)) {
                    credentials = withSeed
                }
            }
            listener.onCredentialsUpdated(this, withSeed)
        }
        synchronized(lock) {
            socket?.cancel()
            socket = null
            relayConnection?.close()
            relayConnection = null
            activeTransport = "relay"
        }
        setState("connecting")
        val conn = LumeRelayConnection(
            client = relayClient,
            credentials = withSeed,
            seed = seed,
            scheduler = scheduler,
            listener = object : LumeRelayListener {
                override fun onAuthenticated() {
                    if (!isCurrent(withSeed, activeGeneration)) return
                    synchronized(lock) {
                        reconnectAttempt = 0
                        reconnectFuture?.cancel(false)
                        reconnectFuture = null
                        discoveryInProgress = false
                        activeTransport = "relay"
                    }
                    setState("connected")
                }

                override fun onSnapshot(snapshot: JSONObject, sequence: Long) {
                    if (!isCurrent(withSeed, activeGeneration)) return
                    advance(snapshot)
                    listener.onSnapshot(this@LumePeerConnection, snapshot, sequence)
                    checkLanSoon(activeGeneration, LAN_RETURN_DELAY_MS)
                }

                override fun onUpdate(snapshot: JSONObject, events: JSONArray?) {
                    if (!isCurrent(withSeed, activeGeneration)) return
                    advance(snapshot)
                    listener.onUpdate(this@LumePeerConnection, snapshot, events)
                }

                override fun onPatch(snapshot: JSONObject, patch: JSONObject, events: JSONArray?) {
                    if (!isCurrent(withSeed, activeGeneration)) return
                    listener.onPatch(this@LumePeerConnection, patch, advance(snapshot), events)
                }

                override fun onStreamError(
                    code: String,
                    message: String,
                    unauthorized: Boolean,
                    fromRelay: Boolean,
                ) {
                    if (!isCurrent(withSeed, activeGeneration)) return
                    if (unauthorized && !fromRelay && code in PERMANENT_AUTH_ERROR_CODES) {
                        handleRevoked(withSeed, activeGeneration)
                    } else {
                        listener.onStreamError(this@LumePeerConnection, code, message, retryable = true)
                    }
                }

                override fun onDisconnected(reason: String?) {
                    if (!isCurrent(withSeed, activeGeneration)) return
                    synchronized(lock) {
                        if (relayConnection != null && !relayConnection!!.isAuthenticated) {
                            relayConnection = null
                        }
                    }
                    scheduleReconnect(withSeed, activeGeneration, reason, fromRelay = true)
                }

                override fun onNodePresence(online: Boolean) {
                    if (!isCurrent(withSeed, activeGeneration)) return
                    if (!online) {
                        advance(null)
                    }
                    listener.onNodePresence(this@LumePeerConnection, online)
                    // The computer may be out of the Relay and still in the next room.
                    if (!online) checkLanSoon(activeGeneration, 0)
                }
            },
        )
        synchronized(lock) {
            if (!isCurrentLocked(withSeed, activeGeneration)) {
                conn.close()
                return
            }
            relayConnection = conn
        }
        try {
            conn.connect()
        } catch (error: Exception) {
            conn.close()
            scheduleReconnect(withSeed, activeGeneration, error.message, fromRelay = true)
        }
    }

    private fun socketListener(
        config: LumeStoredCredentials,
        activeGeneration: Long,
    ) = object : WebSocketListener() {
        private val cachedTransportKey = LumeTransportCrypto.keyFromToken(config.token)

        override fun onOpen(webSocket: WebSocket, response: Response) {
            if (!isCurrent(config, activeGeneration)) {
                webSocket.cancel()
                return
            }
            setState("authenticating")
            val activeStreamNonce = randomValue(18)
            val requestNonce = randomValue(16)
            synchronized(lock) {
                streamNonce = activeStreamNonce
                receivedSequence = 0
                streamSnapshot = null
            }
            val payload = JSONObject()
                .put("timestamp", System.currentTimeMillis())
                .put("requestNonce", requestNonce)
                .put("streamNonce", activeStreamNonce)
                .put("patches", true)
            val encrypted = LumeTransportCrypto.encrypt(
                cachedTransportKey,
                payload.toString(),
                "lume-stream-auth-v1",
            )
            val authentication = JSONObject()
                .put("deviceId", config.deviceId)
                .put("nonce", encrypted.nonce)
                .put("ciphertext", encrypted.ciphertext)
            if (!webSocket.send(authentication.toString())) {
                scheduleReconnect(config, activeGeneration, "Authentication could not be sent.", fromRelay = false)
            }
        }

        override fun onMessage(webSocket: WebSocket, text: String) {
            if (!isCurrent(config, activeGeneration)) return
            try {
                handleStreamMessage(config, activeGeneration, cachedTransportKey, text)
            } catch (error: Exception) {
                listener.onStreamError(
                    this@LumePeerConnection,
                    "invalid_stream_message",
                    error.message ?: "The realtime message was invalid.",
                    retryable = true,
                )
            }
        }

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
            if (code == 1008 && reason == "device_revoked") {
                handleRevoked(config, activeGeneration)
            }
            webSocket.close(1000, null)
        }

        override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
            scheduleReconnect(config, activeGeneration, reason.ifBlank { null }, fromRelay = false)
        }

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
            if (response?.code == 401 || response?.code == 403) {
                handleRevoked(config, activeGeneration)
            } else {
                scheduleReconnect(config, activeGeneration, t.message, fromRelay = false)
            }
        }
    }

    private fun handleStreamMessage(
        config: LumeStoredCredentials,
        activeGeneration: Long,
        key: ByteArray,
        text: String,
    ) {
        val outer = JSONObject(text)
        if (outer.optString("type") != "secure_message") return
        val sequence = outer.getLong("sequence")
        val activeNonce: String
        synchronized(lock) {
            if (sequence <= receivedSequence) return
            activeNonce = streamNonce ?: return
        }
        val decoded = LumeTransportCrypto.decrypt(
            key,
            LumeEncryptedEnvelope(
                outer.getString("nonce"),
                outer.getString("ciphertext"),
            ),
            "lume-stream-message-v1:$activeNonce:$sequence",
        )
        val message = JSONObject(decoded)
        synchronized(lock) {
            if (sequence <= receivedSequence) return
            receivedSequence = sequence
        }
        when (message.optString("type")) {
            "hello" -> {
                synchronized(lock) {
                    reconnectAttempt = 0
                    reconnectFuture?.cancel(false)
                    reconnectFuture = null
                    discoveryInProgress = false
                    activeTransport = "lan"
                    lanMissed = false
                }
                setState("connected")
                if (syncRelayOverLanOnHello) {
                    syncRelayKeyOverLan(config, activeGeneration)
                }
            }

            "snapshot" -> {
                val snapshot = message.getJSONObject("snapshot")
                streamSnapshot = snapshot
                streamSnapshotSequence = sequence
                advance(snapshot)
                listener.onSnapshot(this, snapshot, message.optLong("sequence"))
            }

            "update" -> {
                val snapshot = message.getJSONObject("snapshot")
                advance(snapshot)
                listener.onUpdate(this, snapshot, message.optJSONArray("events"))
            }

            "patch" -> {
                val patch = message.getJSONObject("patch")
                val next = streamSnapshot
                    ?.takeIf { patch.optLong("base") == streamSnapshotSequence }
                    ?.let { LumeSnapshotPatch.apply(it, patch) }
                if (next == null) {
                    // Something is missing here: connecting again brings a whole snapshot.
                    synchronized(lock) { socket }?.close(4000, "resync")
                    return
                }
                streamSnapshot = next
                streamSnapshotSequence = sequence
                listener.onPatch(this, patch, advance(next), message.optJSONArray("events"))
            }

            "error" -> {
                listener.onStreamError(
                    this,
                    message.optString("code", "stream_error"),
                    message.optString("message", "Stream error"),
                    message.optBoolean("retryable", true),
                )
            }
        }
    }

    private fun syncRelayKeyOverLan(config: LumeStoredCredentials, activeGeneration: Long) {
        synchronized(lock) {
            if (relaySyncDoneForGeneration == activeGeneration) return
            relaySyncDoneForGeneration = activeGeneration
        }
        scope.launch {
            val updated = runCatching {
                LumeRelayProtocol.registerKeyOverLan(client, config)
            }.getOrNull() ?: return@launch
            if (updated != config) {
                synchronized(lock) {
                    if (isCurrentLocked(config, activeGeneration)) {
                        credentials = updated
                    }
                }
                listener.onCredentialsUpdated(this@LumePeerConnection, updated)
            }
        }
    }

    private fun scheduleReconnect(
        config: LumeStoredCredentials,
        activeGeneration: Long,
        reason: String?,
        fromRelay: Boolean = false,
    ) {
        val delayMs: Long
        val attempt: Int
        val shouldDiscover: Boolean
        val immediateRelayFallback: Boolean
        val currentConfig: LumeStoredCredentials
        synchronized(lock) {
            if (!isCurrentLocked(config, activeGeneration)) return
            if (reconnectFuture?.isDone == false || discoveryInProgress) return
            socket = null
            if (fromRelay) relayConnection = null
            reconnectAttempt += 1
            attempt = reconnectAttempt
            connectionState = "reconnecting"
            currentConfig = credentials
            val localNetwork = isLocalNetworkAvailable()
            immediateRelayFallback = !fromRelay && currentConfig.hasRelay && attempt == 1
            val now = System.currentTimeMillis()
            shouldDiscover = !immediateRelayFallback &&
                localNetwork &&
                attempt >= 2 &&
                currentConfig.desktopId != null &&
                now - lastDiscoveryAt >= DISCOVERY_INTERVAL_MS
            if (immediateRelayFallback) {
                lanMissed = true
                reconnectFuture = null
                delayMs = 0
            } else if (shouldDiscover) {
                discoveryInProgress = true
                lastDiscoveryAt = now
                reconnectFuture = null
                delayMs = 0
            } else {
                val multiplier = 1L shl min(attempt - 1, 5)
                delayMs = min(15_000L, 500L * multiplier)
                val useRelayNext = currentConfig.hasRelay &&
                    (!currentConfig.hasGateway || !localNetwork || !fromRelay)
                reconnectFuture = scheduler.schedule(
                    { openConnection(currentConfig, activeGeneration, preferRelay = useRelayNext) },
                    delayMs,
                    TimeUnit.MILLISECONDS,
                )
            }
        }
        if (immediateRelayFallback) {
            listener.onStateChanged(this, "reconnecting", "relay", "Connecting via Relay…", attempt, null)
            openConnection(currentConfig, activeGeneration, preferRelay = true)
            return
        }
        listener.onStateChanged(
            this,
            "reconnecting",
            activeTransport,
            if (shouldDiscover) "Looking for this Lume desktop on the local network." else reason,
            attempt,
            delayMs.takeUnless { shouldDiscover },
        )
        if (shouldDiscover) discoverGateway(currentConfig, activeGeneration)
    }

    private fun discoverGateway(config: LumeStoredCredentials, activeGeneration: Long) {
        scope.launch {
            val discoveredGateway = runCatching {
                discovery.findGateway(config.desktopId!!)
            }.getOrNull()
            val candidate = discoveredGateway
                ?.takeIf { it != config.gateway }
                ?.let { config.copy(gateway = it) }
            val authenticated = candidate != null && runCatching {
                LumeGatewayProbe.authenticate(client, candidate, candidate.gateway)
            }.getOrDefault(false)
            if (authenticated) {
                val verified = checkNotNull(candidate)
                val nextGeneration: Long
                synchronized(lock) {
                    if (!isCurrentLocked(config, activeGeneration)) {
                        discoveryInProgress = false
                        return@launch
                    }
                    generation += 1
                    nextGeneration = generation
                    credentials = verified
                    reconnectAttempt = 0
                    reconnectFuture?.cancel(false)
                    reconnectFuture = null
                    discoveryInProgress = false
                    streamNonce = null
                    receivedSequence = 0
                    connectionState = "connecting"
                }
                listener.onCredentialsUpdated(this@LumePeerConnection, verified)
                listener.onStateChanged(this@LumePeerConnection, "connecting", "lan", "Lume desktop found on the local network.")
                openSocket(verified, nextGeneration)
                return@launch
            }
            synchronized(lock) {
                if (!isCurrentLocked(config, activeGeneration)) {
                    discoveryInProgress = false
                    return@launch
                }
                discoveryInProgress = false
            }
            scheduleReconnect(config, activeGeneration, "The paired Lume desktop was not found on the local network.")
        }
    }

    private fun handleRevoked(config: LumeStoredCredentials, activeGeneration: Long) {
        if (!isCurrent(config, activeGeneration)) return
        close("device_revoked")
        listener.onDeviceRevoked(this)
    }

    private fun setState(next: String) {
        synchronized(lock) {
            connectionState = next
        }
        listener.onStateChanged(this, next, activeTransport)
    }

    private fun isCurrent(config: LumeStoredCredentials, activeGeneration: Long): Boolean =
        synchronized(lock) { isCurrentLocked(config, activeGeneration) }

    private fun isCurrentLocked(config: LumeStoredCredentials, activeGeneration: Long): Boolean =
        generation == activeGeneration &&
            credentials.deviceId == config.deviceId &&
            credentials.gateway == config.gateway

    private fun isLocalNetworkAvailable(): Boolean = isLocalNetworkAvailable(context)

    private fun realtimeUrl(gateway: String): String {
        val uri = URI(gateway)
        val scheme = when (uri.scheme.lowercase()) {
            "http" -> "ws"
            "https" -> "wss"
            else -> throw IllegalArgumentException("Unsupported gateway scheme.")
        }
        return URI(scheme, uri.userInfo, uri.host, uri.port, REALTIME_PATH, null, null).toString()
    }

    private fun randomValue(bytes: Int): String {
        val value = ByteArray(bytes)
        random.nextBytes(value)
        return LumeTransportCrypto.encode(value)
    }

    companion object {
        const val REALTIME_PATH = "/api/v1/ws"
        const val REALTIME_SUBPROTOCOL = "lume.hub.v1"
        private const val DISCOVERY_INTERVAL_MS = 15_000L
        private const val LAN_HEAD_START_MS = 600L
        private const val LAN_RETURN_DELAY_MS = 3_000L
        private const val LAN_RETURN_INTERVAL_MS = 60_000L
        private const val PENDING_REQUESTS_WAIT_MS = 10_000L
        private const val ALIVE_TIMEOUT_MS = 1_500L
        val PERMANENT_AUTH_ERROR_CODES = setOf("invalid_device", "invalid_token", "device_revoked", "unauthorized")
        private val JSON_MEDIA_TYPE = "application/json; charset=utf-8".toMediaType()
        private val sharedRandom = SecureRandom()

        fun isLocalNetworkAvailable(context: Context): Boolean = runCatching {
            val cm = context.applicationContext.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
                ?: return true
            val active = cm.activeNetwork ?: return true
            val caps = cm.getNetworkCapabilities(active) ?: return true
            caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ||
                caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
        }.getOrDefault(true)

        fun sendLanSecureHttp(
            client: OkHttpClient,
            config: LumeStoredCredentials,
            method: String,
            path: String,
            requestBody: JSONObject,
            onSuccess: (JSONObject) -> Unit,
            onFailure: (Int, String, String?, Boolean) -> Unit,
        ) {
            val nonceBytes = ByteArray(16)
            sharedRandom.nextBytes(nonceBytes)
            val requestNonce = LumeTransportCrypto.encode(nonceBytes)
            val payload = JSONObject()
                .put("method", method)
                .put("path", path)
                .put("body", requestBody)
                .put("timestamp", System.currentTimeMillis())
                .put("requestNonce", requestNonce)
            val key = LumeTransportCrypto.keyFromToken(config.token)
            val encrypted = LumeTransportCrypto.encrypt(key, payload.toString(), "lume-secure-request-v1")
            val body = JSONObject()
                .put("deviceId", config.deviceId)
                .put("nonce", encrypted.nonce)
                .put("ciphertext", encrypted.ciphertext)
                .toString()
                .toRequestBody(JSON_MEDIA_TYPE)
            val request = Request.Builder()
                .url("${config.gateway}/api/v1/secure")
                .post(body)
                .build()
            client.newCall(request).enqueue(object : Callback {
                override fun onFailure(call: Call, e: java.io.IOException) {
                    onFailure(0, e.message ?: "The request could not be sent.", "REQUEST_FAILED", true)
                }

                override fun onResponse(call: Call, response: Response) {
                    response.use {
                        try {
                            val outer = JSONObject(response.body.string())
                            if (!response.isSuccessful) {
                                val code = outer.optJSONObject("error")?.optString("code")
                                val message = outer.optJSONObject("error")?.optString("message")
                                    ?: "Lume returned ${response.code}."
                                onFailure(response.code, message, code, false)
                                return
                            }
                            val decoded = LumeTransportCrypto.decrypt(
                                key,
                                LumeEncryptedEnvelope(outer.getString("nonce"), outer.getString("ciphertext")),
                                "lume-secure-response-v1:$requestNonce",
                            )
                            val secureResponse = JSONObject(decoded)
                            val status = secureResponse.optInt("status", 500)
                            val responseBody = secureResponse.optJSONObject("body") ?: JSONObject()
                            if (status !in 200..299) {
                                val code = responseBody.optJSONObject("error")?.optString("code")
                                val message = responseBody.optJSONObject("error")?.optString("message")
                                    ?: "Lume returned $status."
                                onFailure(status, message, code, false)
                                return
                            }
                            onSuccess(responseBody)
                        } catch (error: Exception) {
                            onFailure(500, "The Lume response was invalid.", "REQUEST_FAILED", false)
                        }
                    }
                }
            })
        }
    }
}

/**
 * Process-wide registry of live peer connections (foreground plugin or background service),
 * enabling notification quick actions to execute over the already-open encrypted channel
 * without launching an activity.
 */
internal object LumeConnectionRegistry {
    private val peers = ConcurrentHashMap<String, LumePeerConnection>()

    fun register(peer: LumePeerConnection) {
        peers[peer.id] = peer
    }

    fun unregister(peer: LumePeerConnection) {
        peers.remove(peer.id, peer)
    }

    fun find(computerId: String?): LumePeerConnection? {
        if (!computerId.isNullOrBlank()) {
            peers[computerId]?.let { return it }
        }
        return peers.values.firstOrNull()
    }

    suspend fun sendCommand(
        context: Context,
        computerId: String?,
        command: JSONObject,
    ): Result<JSONObject> {
        val activePeer = find(computerId)
        if (activePeer != null) {
            val result = withTimeoutOrNull(10_000L) {
                suspendCancellableCoroutine<Result<JSONObject>> { cont ->
                    activePeer.sendSecureRequest(
                        method = "POST",
                        path = "/api/v1/commands",
                        requestBody = command,
                        onSuccess = { body ->
                            if (cont.isActive) cont.resume(Result.success(body))
                        },
                        onFailure = { _, message, _ ->
                            if (cont.isActive) cont.resume(Result.failure(IllegalStateException(message)))
                        },
                    )
                }
            }
            if (result != null) return result
        }

        // Cold fallback: load credentials from Keystore and deliver directly over LAN or one-shot Relay.
        val store = LumeCredentialStore(context.applicationContext)
        val creds = (computerId?.takeIf(String::isNotBlank)?.let { store.findById(it) } ?: store.read())
            ?: return Result.failure(IllegalStateException("Computer credentials not found."))
        val httpClient = OkHttpClient.Builder()
            .connectTimeout(5, TimeUnit.SECONDS)
            .readTimeout(8, TimeUnit.SECONDS)
            .build()
        try {
            if (creds.hasGateway && LumePeerConnection.isLocalNetworkAvailable(context)) {
                val lanResult = withTimeoutOrNull(6_000L) {
                    suspendCancellableCoroutine<Result<JSONObject>> { cont ->
                        LumePeerConnection.sendLanSecureHttp(
                            client = httpClient,
                            config = creds,
                            method = "POST",
                            path = "/api/v1/commands",
                            requestBody = command,
                            onSuccess = { body -> if (cont.isActive) cont.resume(Result.success(body)) },
                            onFailure = { _, message, _, _ ->
                                if (cont.isActive) cont.resume(Result.failure(IllegalStateException(message)))
                            },
                        )
                    }
                }
                if (lanResult != null && lanResult.isSuccess) return lanResult
            }
            if (creds.hasRelay) {
                return sendOneShotRelayCommand(httpClient, creds, command)
            }
            return Result.failure(IllegalStateException("Could not reach Lume on LAN or Relay."))
        } finally {
            httpClient.dispatcher.executorService.shutdown()
            httpClient.connectionPool.evictAll()
        }
    }

    private suspend fun sendOneShotRelayCommand(
        baseClient: OkHttpClient,
        credentials: LumeStoredCredentials,
        command: JSONObject,
    ): Result<JSONObject> {
        val (withSeed, seed) = LumeRelayProtocol.ensureSeed(credentials)
        val scheduler = Executors.newSingleThreadScheduledExecutor()
        val relayHttp = baseClient.newBuilder().pingInterval(0, TimeUnit.MILLISECONDS).build()
        var conn: LumeRelayConnection? = null
        return try {
            withTimeoutOrNull(12_000L) {
                suspendCancellableCoroutine<Result<JSONObject>> { cont ->
                    val created = LumeRelayConnection(
                        client = relayHttp,
                        credentials = withSeed,
                        seed = seed,
                        scheduler = scheduler,
                        listener = object : LumeRelayListener {
                            override fun onAuthenticated() {
                                conn?.sendSecureRequest(
                                    method = "POST",
                                    path = "/api/v1/commands",
                                    body = command,
                                    onSuccess = { body ->
                                        if (cont.isActive) cont.resume(Result.success(body))
                                    },
                                    onFailure = { _, message, _ ->
                                        if (cont.isActive) cont.resume(Result.failure(IllegalStateException(message)))
                                    },
                                )
                            }

                            override fun onSnapshot(snapshot: JSONObject, sequence: Long) {}
                            override fun onUpdate(snapshot: JSONObject, events: JSONArray?) {}
                            override fun onStreamError(code: String, message: String, unauthorized: Boolean, fromRelay: Boolean) {
                                if (cont.isActive) cont.resume(Result.failure(IllegalStateException(message)))
                            }

                            override fun onDisconnected(reason: String?) {
                                if (cont.isActive) cont.resume(Result.failure(IllegalStateException(reason ?: "Relay disconnected")))
                            }
                        },
                    )
                    conn = created
                    cont.invokeOnCancellation { created.close() }
                    try {
                        created.connect()
                    } catch (error: Exception) {
                        if (cont.isActive) cont.resume(Result.failure(error))
                    }
                }
            } ?: Result.failure(IllegalStateException("Relay command timed out."))
        } finally {
            conn?.close()
            scheduler.shutdownNow()
        }
    }
}
