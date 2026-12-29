package com.tulerws.lume.mobile

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.os.IBinder
import androidx.core.content.ContextCompat
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient
import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

internal class LumeRealtimeService : Service() {
    private val lock = Any()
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
    private lateinit var snapshotSaver: LumeSnapshotSaver
    private lateinit var discovery: LumeDiscovery
    private lateinit var notifier: LumeAgentNotifier

    private val peers = ConcurrentHashMap<String, LumePeerConnection>()
    private val peerOrder = ArrayList<String>()

    @Volatile
    private var connectionDetail: String = ""

    @Volatile
    private var lastNotificationFingerprint: String = ""

    override fun onCreate() {
        super.onCreate()
        credentialStore = LumeCredentialStore(applicationContext)
        snapshotCache = LumeSnapshotCache(applicationContext)
        snapshotSaver = LumeSnapshotSaver(scope, snapshotCache)
        discovery = LumeDiscovery(applicationContext)
        notifier = LumeAgentNotifier(applicationContext)
        startForeground(
            NOTIFICATION_ID,
            buildInitialNotification(),
        )
        running = this
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (!LumeNativePreferences.backgroundEnabled(applicationContext)) {
            stopSelf()
            return START_NOT_STICKY
        }
        val app = connectionsKeeper
        if (app != null) {
            app()
            return START_STICKY
        }
        monitor()
        return START_STICKY
    }

    /** Opens connections of its own, for when the app has none. */
    private fun monitor() {
        scope.launch {
            val store = credentialStore.readStore()
            val profiles = store.monitoredProfiles()
            if (profiles.isEmpty()) {
                stopSelf()
                return@launch
            }
            syncPeers(profiles)
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onDestroy() {
        if (running === this) running = null
        val currentPeers: List<LumePeerConnection>
        synchronized(lock) {
            currentPeers = peers.values.toList()
            peers.clear()
            peerOrder.clear()
        }
        for (peer in currentPeers) {
            peer.close("Background monitoring stopped")
        }
        scope.cancel()
        scheduler.shutdownNow()
        snapshotCache.close()
        client.dispatcher.executorService.shutdown()
        client.connectionPool.evictAll()
        super.onDestroy()
    }

    private suspend fun syncPeers(profiles: List<LumeStoredCredentials>) {
        val desiredIds = profiles.map { it.id }.toSet()
        val toClose = mutableListOf<LumePeerConnection>()
        val toStart = mutableListOf<LumePeerConnection>()

        synchronized(lock) {
            peerOrder.clear()
            for (profile in profiles) {
                peerOrder.add(profile.id)
            }
            for ((id, peer) in peers) {
                if (id !in desiredIds) {
                    toClose.add(peer)
                }
            }
            for (peer in toClose) {
                peers.remove(peer.id)
            }
            for (profile in profiles) {
                val existing = peers[profile.id]
                if (existing != null &&
                    existing.credentials.deviceId == profile.deviceId &&
                    existing.credentials.gateway == profile.gateway &&
                    existing.credentials.relayRoom == profile.relayRoom
                ) {
                    existing.updateCredentials(profile)
                    continue
                }
                existing?.let { toClose.add(it) }
                val created = createPeer(profile)
                peers[profile.id] = created
                toStart.add(created)
            }
        }

        for (peer in toClose) {
            peer.close("Computer removed from background monitoring")
        }

        // Seed cached snapshots immediately so avatars/agents render without blank flash.
        for (peer in toStart) {
            val cached = runCatching { snapshotCache.read(peer.credentials.deviceId) }.getOrNull()
            if (cached != null) {
                runCatching { JSONObject(cached.json) }.getOrNull()?.let { peer.seedSnapshot(it) }
            }
        }
        refreshLiveNotification(
            detail = tr("Connecting to Lume…", "Conectando ao Lume…"),
            force = true,
        )
        for (peer in toStart) {
            peer.start(preferRelay = !peer.credentials.hasGateway)
        }
    }

    private fun createPeer(profile: LumeStoredCredentials): LumePeerConnection {
        return LumePeerConnection(
            context = applicationContext,
            initialCredentials = profile,
            client = client,
            relayClient = relayClient,
            scheduler = scheduler,
            scope = scope,
            discovery = discovery,
            syncRelayOverLanOnHello = false,
            listener = object : LumePeerListener {
                override fun onStateChanged(
                    peer: LumePeerConnection,
                    state: String,
                    transport: String,
                    reason: String?,
                    attempt: Int,
                    retryInMs: Long?,
                ) {
                    val detail = when (state) {
                        "connected" -> if (transport == "relay") {
                            tr("Monitoring your Lume agents (Relay)", "Monitorando seus agentes (Relay)")
                        } else {
                            tr("Monitoring your Lume agents", "Monitorando seus agentes")
                        }
                        "reconnecting" -> tr("Reconnecting to Lume…", "Reconectando ao Lume…")
                        else -> tr("Connecting to Lume…", "Conectando ao Lume…")
                    }
                    refreshLiveNotification(detail = detail)
                }

                override fun onSnapshot(peer: LumePeerConnection, snapshot: JSONObject, sequence: Long) {
                    val multi = peers.size > 1
                    notifier.observe(
                        snapshot = snapshot,
                        computerId = peer.id,
                        computerName = peer.displayName(),
                        showComputerName = multi,
                    )
                    refreshLiveNotification()
                    snapshotSaver.offer(peer.credentials.deviceId, snapshot)
                }

                override fun onUpdate(peer: LumePeerConnection, snapshot: JSONObject, events: JSONArray?) {
                    val multi = peers.size > 1
                    notifier.observeEvents(events)
                    notifier.observe(
                        snapshot = snapshot,
                        computerId = peer.id,
                        computerName = peer.displayName(),
                        showComputerName = multi,
                    )
                    refreshLiveNotification()
                    snapshotSaver.offer(peer.credentials.deviceId, snapshot)
                }

                override fun onPatch(
                    peer: LumePeerConnection,
                    patch: JSONObject,
                    state: LumeSnapshotState,
                    events: JSONArray?,
                ) {
                    state.snapshot?.let { onUpdate(peer, it, events) }
                }

                override fun onStreamError(
                    peer: LumePeerConnection,
                    code: String,
                    message: String,
                    retryable: Boolean,
                ) {
                    // Handled by peer reconnect loop in background.
                }

                override fun onDeviceRevoked(peer: LumePeerConnection) {
                    val remainingEmpty: Boolean
                    synchronized(lock) {
                        peers.remove(peer.id)
                        peerOrder.remove(peer.id)
                        remainingEmpty = peers.isEmpty()
                    }
                    scope.launch {
                        runCatching { credentialStore.markRevoked(peer.credentials.deviceId) }
                    }
                    if (remainingEmpty) {
                        refreshLiveNotification(
                            detail = tr("Pair this phone with Lume again.", "Pareie este celular com o Lume novamente."),
                            force = true,
                        )
                        stopSelf()
                    } else {
                        refreshLiveNotification(force = true)
                    }
                }

                override fun onCredentialsUpdated(peer: LumePeerConnection, updated: LumeStoredCredentials) {
                    scope.launch {
                        runCatching { credentialStore.upsert(updated, setActive = false) }
                    }
                }

                override fun onNodePresence(peer: LumePeerConnection, online: Boolean) {
                    refreshLiveNotification(
                        detail = if (online) {
                            tr("Monitoring your Lume agents (Relay)", "Monitorando seus agentes (Relay)")
                        } else {
                            tr("Computer offline on Relay…", "Computador offline no Relay…")
                        },
                    )
                }
            },
        )
    }

    private fun buildInitialNotification(): Notification {
        ensureServiceChannel(this)
        val model = LumeLiveNotificationParser.build(
            snapshot = null,
            connectionDetail = tr("Starting secure monitoring…", "Iniciando monitoramento seguro…"),
            connectionBadge = tr("Connecting", "Conectando"),
            isOnline = false,
            language = Locale.getDefault().language,
            quickActionsEnabled = !LumeNativePreferences.biometricEnabled(applicationContext),
        )
        lastNotificationFingerprint = model.fingerprint
        return LumeLiveNotificationBuilder.build(this, SERVICE_CHANNEL_ID, NOTIFICATION_ID, model)
    }

    private fun refreshLiveNotification(
        detail: String = connectionDetail,
        force: Boolean = false,
    ) {
        ensureServiceChannel(this)
        connectionDetail = detail
        val orderedPeers = synchronized(lock) {
            peerOrder.mapNotNull { peers[it] }.ifEmpty { peers.values.toList() }
        }
        val inputs = orderedPeers.map { peer ->
            val online = peer.connectionState == "connected"
            val transportBadge = if (peer.activeTransport == "relay") "Relay" else "LAN"
            LiveComputerSnapshotInput(
                computerId = peer.id,
                computerName = peer.displayName(),
                snapshot = peer.latestSnapshot,
                isOnline = online,
                transportBadge = transportBadge,
            )
        }
        val model = LumeLiveNotificationParser.buildMulti(
            computers = inputs,
            connectionDetail = detail,
            language = Locale.getDefault().language,
            quickActionsEnabled = !LumeNativePreferences.biometricEnabled(applicationContext),
        )
        if (!force && model.fingerprint == lastNotificationFingerprint) return
        lastNotificationFingerprint = model.fingerprint
        val notification = LumeLiveNotificationBuilder.build(this, SERVICE_CHANNEL_ID, NOTIFICATION_ID, model)
        runCatching {
            getSystemService(NotificationManager::class.java)?.notify(NOTIFICATION_ID, notification)
        }
    }

    private fun tr(english: String, portuguese: String): String =
        if (Locale.getDefault().language.lowercase().startsWith("pt")) portuguese else english

    companion object {
        internal const val NOTIFICATION_ID = 6200
        internal const val SERVICE_CHANNEL_ID = "lume-background-monitoring"

        /**
         * Set while the app has the connections. In the background it keeps them, and the service only keeps the process
         * awake: coming back finds everything as it is, with no connection to open. Called when the service starts.
         */
        @Volatile
        internal var connectionsKeeper: (() -> Unit)? = null

        @Volatile
        private var running: LumeRealtimeService? = null

        /** The app is closing: the monitoring goes on without it. */
        internal fun takeOver() {
            connectionsKeeper = null
            running?.monitor()
        }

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
