package com.tulerws.lume.mobile

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import org.json.JSONObject
import java.net.URI
import java.security.SecureRandom
import java.util.Locale
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import kotlin.math.min

internal class LumeRealtimeService : Service() {
    private val lock = Any()
    private val random = SecureRandom()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val scheduler = Executors.newSingleThreadScheduledExecutor()
    private val client = OkHttpClient.Builder()
        .connectTimeout(6, TimeUnit.SECONDS)
        .readTimeout(0, TimeUnit.MILLISECONDS)
        .pingInterval(15, TimeUnit.SECONDS)
        .build()
    private val relayClient = client.newBuilder()
        .pingInterval(0, TimeUnit.MILLISECONDS)
        .build()
    private lateinit var credentialStore: LumeCredentialStore
    private lateinit var snapshotCache: LumeSnapshotCache
    private lateinit var discovery: LumeDiscovery
    private lateinit var notifier: LumeAgentNotifier
    private var credentials: LumeStoredCredentials? = null
    private var socket: WebSocket? = null
    private var relayConnection: LumeRelayConnection? = null
    private var reconnectFuture: ScheduledFuture<*>? = null
    private var generation = 0L
    private var reconnectAttempt = 0
    private var streamNonce: String? = null
    private var receivedSequence = 0L
    private var discoveryInProgress = false
    private var lastDiscoveryAt = 0L
    @Volatile private var latestSnapshot: JSONObject? = null
    @Volatile private var connectionDetail: String = ""
    @Volatile private var connectionBadge: String = "Lume"
    @Volatile private var connectionOnline: Boolean = false
    @Volatile private var lastNotificationFingerprint: String = ""

    override fun onCreate() {
        super.onCreate()
        credentialStore = LumeCredentialStore(applicationContext)
        snapshotCache = LumeSnapshotCache(applicationContext)
        discovery = LumeDiscovery(applicationContext)
        notifier = LumeAgentNotifier(applicationContext)
        startForeground(
            NOTIFICATION_ID,
            buildLiveNotification(
                detail = tr("Starting secure monitoring…", "Iniciando monitoramento seguro…"),
                badge = tr("Connecting", "Conectando"),
                online = false,
            ),
        )
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (!LumeNativePreferences.backgroundEnabled(applicationContext)) {
            stopSelf()
            return START_NOT_STICKY
        }
        scope.launch {
            val stored = credentialStore.read()
            if (stored == null) {
                stopSelf()
            } else {
                // Seed the custom live notification immediately from the last cached snapshot
                // so running agents and avatars appear with zero blank flash on background transition.
                runCatching { snapshotCache.read(stored.deviceId) }.getOrNull()?.let { restored ->
                    runCatching { JSONObject(restored.json) }.getOrNull()?.let { cached ->
                        latestSnapshot = cached
                        val initialBadge = if (stored.hasRelay && !stored.hasGateway) "Relay" else "LAN"
                        refreshLiveNotification(badge = initialBadge, online = true)
                    }
                }
                beginConnection(stored)
            }
        }
        return START_STICKY
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onDestroy() {
        synchronized(lock) {
            generation += 1
            reconnectFuture?.cancel(false)
            reconnectFuture = null
            socket?.cancel()
            socket = null
            relayConnection?.close()
            relayConnection = null
        }
        scope.cancel()
        scheduler.shutdownNow()
        snapshotCache.close()
        client.dispatcher.executorService.shutdown()
        client.connectionPool.evictAll()
        super.onDestroy()
    }

    private fun beginConnection(next: LumeStoredCredentials) {
        val nextGeneration: Long
        synchronized(lock) {
            if (credentials == next && (socket != null || relayConnection != null)) return
            generation += 1
            nextGeneration = generation
            credentials = next
            reconnectAttempt = 0
            reconnectFuture?.cancel(false)
            reconnectFuture = null
            socket?.cancel()
            socket = null
            relayConnection?.close()
            relayConnection = null
            streamNonce = null
            receivedSequence = 0
            discoveryInProgress = false
        }
        updateForeground(
            detail = tr("Connecting to Lume…", "Conectando ao Lume…"),
            badge = tr("Connecting", "Conectando"),
            online = false,
        )
        openConnection(next, nextGeneration, preferRelay = !next.hasGateway)
    }

    private fun openConnection(
        config: LumeStoredCredentials,
        activeGeneration: Long,
        preferRelay: Boolean = false,
    ) {
        if (!isCurrent(config, activeGeneration)) return
        val shouldUseRelay = config.hasRelay && (preferRelay || !config.hasGateway || !isLocalNetworkAvailable())
        if (shouldUseRelay) {
            openRelay(config, activeGeneration)
        } else if (config.hasGateway) {
            openSocket(config, activeGeneration)
        } else {
            scheduleReconnect(config, activeGeneration, fromRelay = preferRelay)
        }
    }

    private fun openSocket(config: LumeStoredCredentials, activeGeneration: Long) {
        if (!isCurrent(config, activeGeneration)) return
        synchronized(lock) {
            relayConnection?.close()
            relayConnection = null
        }
        try {
            val request = Request.Builder()
                .url(realtimeUrl(config.gateway))
                .header("Sec-WebSocket-Protocol", REALTIME_SUBPROTOCOL)
                .build()
            socket = client.newWebSocket(request, socketListener(config, activeGeneration))
        } catch (error: Exception) {
            scheduleReconnect(config, activeGeneration, fromRelay = false)
        }
    }

    private fun openRelay(config: LumeStoredCredentials, activeGeneration: Long) {
        if (!isCurrent(config, activeGeneration)) return
        if (!config.hasRelay) {
            scheduleReconnect(config, activeGeneration, fromRelay = true)
            return
        }
        val (withSeed, seed) = LumeRelayProtocol.ensureSeed(config)
        synchronized(lock) {
            socket?.cancel()
            socket = null
            relayConnection?.close()
            relayConnection = null
        }
        val conn = LumeRelayConnection(
            client = relayClient,
            credentials = withSeed,
            seed = seed,
            scheduler = scheduler,
            listener = object : LumeRelayListener {
                override fun onAuthenticated() {
                    if (!isCurrent(config, activeGeneration)) return
                    synchronized(lock) {
                        reconnectAttempt = 0
                        reconnectFuture?.cancel(false)
                        reconnectFuture = null
                        discoveryInProgress = false
                    }
                    updateForeground(
                        detail = tr("Monitoring your Lume agents (Relay)", "Monitorando seus agentes (Relay)"),
                        badge = "Relay",
                        online = true,
                    )
                }

                override fun onSnapshot(snapshot: JSONObject, sequence: Long) {
                    if (!isCurrent(config, activeGeneration)) return
                    latestSnapshot = snapshot
                    notifier.observe(snapshot)
                    refreshLiveNotification(badge = "Relay", online = true)
                    val serialized = snapshot.toString()
                    scope.launch {
                        runCatching { snapshotCache.save(config.deviceId, serialized) }
                    }
                }

                override fun onUpdate(snapshot: JSONObject, events: org.json.JSONArray?) {
                    if (!isCurrent(config, activeGeneration)) return
                    latestSnapshot = snapshot
                    notifier.observeEvents(events)
                    notifier.observe(snapshot)
                    refreshLiveNotification(badge = "Relay", online = true)
                    val serialized = snapshot.toString()
                    scope.launch {
                        runCatching { snapshotCache.save(config.deviceId, serialized) }
                    }
                }

                override fun onStreamError(
                    code: String,
                    message: String,
                    unauthorized: Boolean,
                    fromRelay: Boolean,
                ) {
                    if (!isCurrent(config, activeGeneration)) return
                    if (unauthorized && !fromRelay) {
                        updateForeground(
                            detail = tr("Pair this phone with Lume again.", "Pareie este celular com o Lume novamente."),
                            badge = tr("Offline", "Offline"),
                            online = false,
                        )
                        stopSelf()
                    }
                }

                override fun onDisconnected(reason: String?) {
                    if (!isCurrent(config, activeGeneration)) return
                    synchronized(lock) {
                        relayConnection = null
                    }
                    scheduleReconnect(config, activeGeneration, fromRelay = true)
                }

                override fun onNodePresence(online: Boolean) {
                    if (!isCurrent(config, activeGeneration)) return
                    if (!online) {
                        latestSnapshot = null
                        updateForeground(
                            detail = tr("Computer offline on Relay…", "Computador offline no Relay…"),
                            badge = "Offline",
                            online = false,
                        )
                    } else {
                        refreshLiveNotification(badge = "Relay", online = true)
                    }
                }
            },
        )
        synchronized(lock) {
            if (!isCurrentLocked(config, activeGeneration)) {
                conn.close()
                return
            }
            relayConnection = conn
        }
        try {
            conn.connect()
        } catch (_: Exception) {
            conn.close()
            scheduleReconnect(config, activeGeneration, fromRelay = true)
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
            val activeStreamNonce = randomValue(18)
            val requestNonce = randomValue(16)
            synchronized(lock) {
                streamNonce = activeStreamNonce
                receivedSequence = 0
            }
            val payload = JSONObject()
                .put("timestamp", System.currentTimeMillis())
                .put("requestNonce", requestNonce)
                .put("streamNonce", activeStreamNonce)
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
                scheduleReconnect(config, activeGeneration)
            }
        }

        override fun onMessage(webSocket: WebSocket, text: String) {
            if (!isCurrent(config, activeGeneration)) return
            runCatching { handleStreamMessage(config, cachedTransportKey, text) }
        }

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
            if (code == 1008 && reason == "device_revoked") {
                updateForeground("Pair this phone with Lume again.")
                stopSelf()
            }
            webSocket.close(1000, null)
        }

        override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
            scheduleReconnect(config, activeGeneration)
        }

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
            if (response?.code == 401 || response?.code == 403) {
                updateForeground("Pair this phone with Lume again.")
                stopSelf()
            } else {
                scheduleReconnect(config, activeGeneration)
            }
        }
    }

    private fun handleStreamMessage(
        config: LumeStoredCredentials,
        key: ByteArray,
        text: String,
    ) {
        val outer = JSONObject(text)
        if (outer.optString("type") != "secure_message") return
        val sequence = outer.getLong("sequence")
        val activeNonce = synchronized(lock) {
            if (sequence <= receivedSequence) return
            streamNonce ?: return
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
                }
                updateForeground(
                    detail = tr("Monitoring your Lume agents", "Monitorando seus agentes"),
                    badge = "LAN",
                    online = true,
                )
            }

            "snapshot", "update" -> {
                val snapshot = message.getJSONObject("snapshot")
                latestSnapshot = snapshot
                if (message.optString("type") == "update") notifier.observeEvents(message.optJSONArray("events"))
                notifier.observe(snapshot)
                refreshLiveNotification(badge = "LAN", online = true)
                scope.launch {
                    runCatching { snapshotCache.save(config.deviceId, snapshot.toString()) }
                }
            }
        }
    }

    private fun scheduleReconnect(
        config: LumeStoredCredentials,
        activeGeneration: Long,
        fromRelay: Boolean = false,
    ) {
        val shouldDiscover: Boolean
        val immediateRelayFallback: Boolean
        synchronized(lock) {
            if (!isCurrentLocked(config, activeGeneration)) return
            if (reconnectFuture?.isDone == false || discoveryInProgress) return
            socket = null
            if (fromRelay) relayConnection = null
            reconnectAttempt += 1
            val localNetwork = isLocalNetworkAvailable()
            immediateRelayFallback = !fromRelay && config.hasRelay && reconnectAttempt == 1
            val now = System.currentTimeMillis()
            shouldDiscover = !immediateRelayFallback &&
                localNetwork &&
                reconnectAttempt >= 2 &&
                config.desktopId != null &&
                now - lastDiscoveryAt >= DISCOVERY_INTERVAL_MS
            if (immediateRelayFallback) {
                reconnectFuture = null
            } else if (shouldDiscover) {
                discoveryInProgress = true
                lastDiscoveryAt = now
            } else {
                val multiplier = 1L shl min(reconnectAttempt - 1, 5)
                val delay = min(15_000L, 500L * multiplier)
                val useRelayNext = config.hasRelay &&
                    (!config.hasGateway || !localNetwork || !fromRelay)
                reconnectFuture = scheduler.schedule(
                    { openConnection(config, activeGeneration, preferRelay = useRelayNext) },
                    delay,
                    TimeUnit.MILLISECONDS,
                )
            }
        }
        if (immediateRelayFallback) {
            updateForeground(
                detail = tr("Connecting via Relay…", "Conectando via Relay…"),
                badge = "Relay",
                online = false,
            )
            openConnection(config, activeGeneration, preferRelay = true)
            return
        }
        updateForeground(
            detail = if (shouldDiscover) {
                tr("Finding this Lume desktop…", "Procurando este computador…")
            } else {
                tr("Reconnecting to Lume…", "Reconectando ao Lume…")
            },
            badge = tr("Reconnecting", "Reconectando"),
            online = false,
        )
        if (shouldDiscover) discoverGateway(config, activeGeneration)
    }

    private fun discoverGateway(
        config: LumeStoredCredentials,
        activeGeneration: Long,
    ) {
        scope.launch {
            val candidateGateway = runCatching {
                discovery.findGateway(config.desktopId!!)
            }.getOrNull()
            val candidate = candidateGateway
                ?.takeIf { it != config.gateway }
                ?.let { config.copy(gateway = it) }
            val authenticated = candidate != null && runCatching {
                LumeGatewayProbe.authenticate(client, candidate, candidate.gateway)
            }.getOrDefault(false)
            if (authenticated) {
                val verified = checkNotNull(candidate)
                runCatching { credentialStore.save(verified) }
                beginConnection(verified)
                return@launch
            }
            synchronized(lock) {
                if (!isCurrentLocked(config, activeGeneration)) return@launch
                discoveryInProgress = false
            }
            scheduleReconnect(config, activeGeneration)
        }
    }

    private fun isCurrent(config: LumeStoredCredentials, activeGeneration: Long): Boolean =
        synchronized(lock) { isCurrentLocked(config, activeGeneration) }

    private fun isCurrentLocked(
        config: LumeStoredCredentials,
        activeGeneration: Long,
    ): Boolean {
        val current = credentials ?: return false
        return generation == activeGeneration &&
            current.deviceId == config.deviceId &&
            current.gateway == config.gateway
    }

    private fun isLocalNetworkAvailable(): Boolean = runCatching {
        val cm = applicationContext.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            ?: return true
        val active = cm.activeNetwork ?: return true
        val caps = cm.getNetworkCapabilities(active) ?: return true
        caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ||
            caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
    }.getOrDefault(true)

    private fun tr(english: String, portuguese: String): String =
        if (Locale.getDefault().language.lowercase().startsWith("pt")) portuguese else english

    private fun updateForeground(
        detail: String,
        badge: String = connectionBadge,
        online: Boolean = connectionOnline,
    ) {
        val notification = buildLiveNotification(detail, badge, online, force = false) ?: return
        val manager = getSystemService(NotificationManager::class.java)
        manager.notify(NOTIFICATION_ID, notification)
    }

    private fun refreshLiveNotification(badge: String, online: Boolean) {
        val notification = buildLiveNotification(connectionDetail, badge, online, force = false) ?: return
        val manager = getSystemService(NotificationManager::class.java)
        manager.notify(NOTIFICATION_ID, notification)
    }

    private fun buildLiveNotification(
        detail: String,
        badge: String,
        online: Boolean,
        force: Boolean,
    ): Notification? {
        ensureServiceChannel()
        connectionDetail = detail
        connectionBadge = badge
        connectionOnline = online
        val model = LumeLiveNotificationParser.build(
            snapshot = if (online) latestSnapshot else null,
            connectionDetail = detail,
            connectionBadge = badge,
            isOnline = online,
            language = Locale.getDefault().language,
        )
        if (!force && model.fingerprint == lastNotificationFingerprint) return null
        lastNotificationFingerprint = model.fingerprint
        return LumeLiveNotificationBuilder.build(this, SERVICE_CHANNEL_ID, NOTIFICATION_ID, model)
    }

    private fun buildLiveNotification(
        detail: String,
        badge: String,
        online: Boolean,
    ): Notification = buildLiveNotification(detail, badge, online, force = true)!!

    private fun ensureServiceChannel() {
        ensureServiceChannel(this)
    }

    private fun realtimeUrl(gateway: String): String {
        val uri = URI(gateway)
        val scheme = if (uri.scheme.equals("https", ignoreCase = true)) "wss" else "ws"
        return URI(scheme, uri.userInfo, uri.host, uri.port, REALTIME_PATH, null, null).toString()
    }

    private fun randomValue(bytes: Int): String {
        val value = ByteArray(bytes)
        random.nextBytes(value)
        return LumeTransportCrypto.encode(value)
    }

    companion object {
        internal const val NOTIFICATION_ID = 6200
        internal const val SERVICE_CHANNEL_ID = "lume-background-monitoring"
        private const val REALTIME_PATH = "/api/v1/ws"
        private const val REALTIME_SUBPROTOCOL = "lume.hub.v1"
        private const val DISCOVERY_INTERVAL_MS = 15_000L

        internal fun ensureServiceChannel(context: Context) {
            val manager = context.applicationContext.getSystemService(NotificationManager::class.java)
            val channel = NotificationChannel(
                SERVICE_CHANNEL_ID,
                "Background monitoring",
                NotificationManager.IMPORTANCE_LOW,
            ).apply {
                description = "Live status of your running Lume agents"
                setShowBadge(false)
            }
            manager.createNotificationChannel(channel)
        }

        internal fun cancelLiveNotification(context: Context) {
            runCatching {
                context.applicationContext
                    .getSystemService(NotificationManager::class.java)
                    ?.cancel(NOTIFICATION_ID)
            }
        }

        fun start(context: Context): Result<Unit> = runCatching {
            ContextCompat.startForegroundService(
                context.applicationContext,
                Intent(context.applicationContext, LumeRealtimeService::class.java),
            )
        }

        fun stop(context: Context) {
            context.applicationContext.stopService(
                Intent(context.applicationContext, LumeRealtimeService::class.java),
            )
        }
    }
}
