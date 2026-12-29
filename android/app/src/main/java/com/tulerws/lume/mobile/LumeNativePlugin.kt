package com.tulerws.lume.mobile

import android.Manifest
import android.app.NotificationManager
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.content.ContextCompat
import com.getcapacitor.JSObject
import com.getcapacitor.Plugin
import com.getcapacitor.PluginCall
import com.getcapacitor.PluginMethod
import com.getcapacitor.annotation.CapacitorPlugin
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient
import org.json.JSONArray
import org.json.JSONObject
import java.net.InetAddress
import java.net.URI
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit

@CapacitorPlugin(name = "LumeNative")
class LumeNativePlugin : Plugin() {
    private val lock = Any()
    private val scheduler = Executors.newSingleThreadScheduledExecutor()
    private val storageScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val client = OkHttpClient.Builder()
        .connectTimeout(6, TimeUnit.SECONDS)
        .readTimeout(0, TimeUnit.MILLISECONDS)
        .pingInterval(15, TimeUnit.SECONDS)
        .build()
    private val relayClient = client.newBuilder()
        .pingInterval(0, TimeUnit.MILLISECONDS)
        .build()

    private val peers = ConcurrentHashMap<String, LumePeerConnection>()
    private val peerOrder = ArrayList<String>()

    @Volatile
    private var primaryComputerId: String? = null

    @Volatile
    private var appInForeground = true

    @Volatile
    private var lastLiveNotificationFingerprint = ""

    private var releaseFuture: ScheduledFuture<*>? = null

    /** The revision of each computer's snapshot the page has. It gets none while it is out of sight. */
    private val shownRevisions = ConcurrentHashMap<String, Long>()

    private lateinit var credentialStore: LumeCredentialStore
    private lateinit var snapshotCache: LumeSnapshotCache
    private lateinit var snapshotSaver: LumeSnapshotSaver
    private lateinit var discovery: LumeDiscovery
    private lateinit var notifier: LumeAgentNotifier

    override fun load() {
        credentialStore = LumeCredentialStore(context.applicationContext)
        snapshotCache = LumeSnapshotCache(context.applicationContext)
        snapshotSaver = LumeSnapshotSaver(storageScope, snapshotCache)
        discovery = LumeDiscovery(context.applicationContext)
        notifier = LumeAgentNotifier(context.applicationContext)
        LumeRealtimeService.connectionsKeeper = { syncForegroundLiveNotification(force = true) }
        LumeRealtimeService.stop(context)
    }

    @PluginMethod
    fun connect(call: PluginCall) {
        val gateway = call.getString("gateway")?.trim()?.trimEnd('/') ?: ""
        val desktopId = call.getString("desktopId")?.trim()?.takeIf(String::isNotEmpty)
        val desktopName = call.getString("desktopName")?.trim()?.takeIf(String::isNotEmpty)
        val deviceName = call.getString("deviceName")?.trim()?.takeIf(String::isNotEmpty)
        val deviceId = call.getString("deviceId")?.trim()
        val token = call.getString("token")?.trim()
        val relayUrl = call.getString("relayUrl")?.trim()?.trimEnd('/')?.takeIf(String::isNotEmpty)
        val relayRoom = call.getString("relayRoom")?.trim()?.takeIf(String::isNotEmpty)
        val relaySeed = call.getString("relaySeed")?.trim()?.takeIf(String::isNotEmpty)
        val hasIdentity = !deviceId.isNullOrEmpty() && !token.isNullOrEmpty()
        val partialIdentity = (!deviceId.isNullOrEmpty()) xor (!token.isNullOrEmpty())
        if (partialIdentity) {
            call.reject("DeviceId and token must be supplied together.", "INVALID_CONNECTION")
            return
        }
        storageScope.launch {
            try {
                val store = if (hasIdentity) {
                    val existing = credentialStore.read()
                    val baseStored = LumeStoredCredentials(
                        gateway = gateway,
                        desktopId = desktopId,
                        deviceId = deviceId!!,
                        token = token!!,
                        relayUrl = relayUrl,
                        relayRoom = relayRoom,
                        relaySeed = relaySeed ?: existing?.relaySeed,
                        name = desktopName,
                        deviceName = deviceName,
                        lastConnectedAt = System.currentTimeMillis(),
                    )
                    val (withSeed, _) = LumeRelayProtocol.ensureSeed(baseStored)
                    validateCredentials(withSeed)
                    credentialStore.upsert(withSeed, setActive = true)
                    credentialStore.readStore()
                } else {
                    val loaded = credentialStore.readStore()
                    val active = loaded.activeProfile()
                        ?: throw IllegalStateException("This phone is not paired with Lume.")
                    val (withSeed, _) = LumeRelayProtocol.ensureSeed(active)
                    validateCredentials(withSeed)
                    if (withSeed != active) {
                        runCatching { credentialStore.upsert(withSeed, setActive = true) }
                        credentialStore.readStore()
                    } else {
                        loaded
                    }
                }
                val profiles = store.monitoredProfiles()
                if (profiles.isEmpty()) {
                    throw IllegalStateException("This phone is not paired with Lume.")
                }
                for (profile in profiles) validateCredentials(profile)
                primaryComputerId = store.activeId ?: profiles.first().id
                syncConnectionsFromProfiles(profiles, call)
            } catch (error: Exception) {
                rejectOnMain(
                    call,
                    error.message ?: "The stored Lume connection is unavailable.",
                    "CREDENTIALS_UNAVAILABLE",
                    error,
                )
            }
        }
    }

    @PluginMethod
    fun connectSaved(call: PluginCall) {
        val id = call.getString("id")?.trim()?.takeIf(String::isNotEmpty)
        if (id == null) {
            call.reject("A saved computer ID is required.", "INVALID_CONNECTION")
            return
        }
        storageScope.launch {
            try {
                val selected = credentialStore.selectActive(id)
                    ?: throw IllegalStateException("This saved computer is no longer stored on this phone.")
                val (withSeed, _) = LumeRelayProtocol.ensureSeed(selected)
                validateCredentials(withSeed)
                if (withSeed != selected) {
                    runCatching { credentialStore.upsert(withSeed, setActive = true) }
                }
                val store = credentialStore.readStore()
                val profiles = store.monitoredProfiles()
                for (profile in profiles) validateCredentials(profile)
                primaryComputerId = selected.id
                syncConnectionsFromProfiles(profiles, call)
            } catch (error: Exception) {
                rejectOnMain(
                    call,
                    error.message ?: "The saved Lume connection is unavailable.",
                    "CREDENTIALS_UNAVAILABLE",
                    error,
                )
            }
        }
    }

    @PluginMethod
    fun setMonitoredConnections(call: PluginCall) {
        val rawIds = call.getArray("ids")
        val activeOverride = call.getString("activeId")?.trim()?.takeIf(String::isNotEmpty)
        val ids = buildList {
            if (rawIds != null) {
                for (index in 0 until rawIds.length()) {
                    rawIds.optString(index).trim().takeIf(String::isNotBlank)?.let(::add)
                }
            }
        }
        storageScope.launch {
            try {
                val store = credentialStore.setMonitoredIds(ids, activeOverride)
                val profiles = store.monitoredProfiles()
                for (profile in profiles) validateCredentials(profile)
                primaryComputerId = store.activeId ?: profiles.firstOrNull()?.id
                if (profiles.isEmpty()) {
                    disconnectAllInternal(stopBackgroundService = true)
                    resolveOnMain(call, statusPayload())
                } else {
                    syncConnectionsFromProfiles(profiles, call)
                }
            } catch (error: Exception) {
                rejectOnMain(
                    call,
                    error.message ?: "Could not update monitored computers.",
                    "CREDENTIALS_UNAVAILABLE",
                    error,
                )
            }
        }
    }

    @PluginMethod
    fun setComputerMonitored(call: PluginCall) {
        val id = call.getString("id")?.trim()?.takeIf(String::isNotEmpty)
        val enabled = call.getBoolean("enabled") ?: true
        if (id == null) {
            call.reject("A saved computer ID is required.", "INVALID_REQUEST")
            return
        }
        storageScope.launch {
            try {
                val store = credentialStore.setMonitored(id, enabled)
                val profiles = store.monitoredProfiles()
                for (profile in profiles) validateCredentials(profile)
                primaryComputerId = store.activeId ?: profiles.firstOrNull()?.id
                if (profiles.isEmpty()) {
                    disconnectAllInternal(stopBackgroundService = true)
                    resolveOnMain(call, statusPayload())
                } else {
                    syncConnectionsFromProfiles(profiles, call)
                }
            } catch (error: Exception) {
                rejectOnMain(
                    call,
                    error.message ?: "Could not update monitored computers.",
                    "CREDENTIALS_UNAVAILABLE",
                    error,
                )
            }
        }
    }

    @PluginMethod
    fun listSavedConnections(call: PluginCall) {
        storageScope.launch {
            try {
                val store = credentialStore.readStore()
                val connections = JSONArray()
                for (item in store.profiles) {
                    connections.put(savedConnectionJson(item))
                }
                val result = JSObject()
                result.put("activeId", store.activeId ?: JSONObject.NULL)
                result.put("autoConnect", store.autoConnect)
                result.put("monitoredIds", JSONArray(store.monitoredProfiles().map { it.id }))
                result.put("connections", connections)
                resolveOnMain(call, result)
            } catch (error: Exception) {
                rejectOnMain(call, "Saved computers could not be read.", "CREDENTIALS_UNAVAILABLE", error)
            }
        }
    }

    @PluginMethod
    fun renameSavedConnection(call: PluginCall) {
        val id = call.getString("id")?.trim()?.takeIf(String::isNotEmpty)
        val name = call.getString("name")?.trim()?.takeIf(String::isNotEmpty)
        if (id == null || name == null) {
            call.reject("A valid computer ID and name are required.", "INVALID_REQUEST")
            return
        }
        storageScope.launch {
            try {
                val updated = credentialStore.rename(id, name)
                if (updated) {
                    peers[id]?.let { peer ->
                        peer.updateCredentials(peer.credentials.copy(name = name))
                    }
                    syncForegroundLiveNotification(force = true)
                }
                resolveOnMain(call, JSObject().put("updated", updated))
            } catch (error: Exception) {
                rejectOnMain(call, "Could not rename the saved computer.", "CREDENTIALS_UNAVAILABLE", error)
            }
        }
    }

    @PluginMethod
    fun removeSavedConnection(call: PluginCall) {
        val id = call.getString("id")?.trim()?.takeIf(String::isNotEmpty)
        if (id == null) {
            call.reject("A saved computer ID is required.", "INVALID_REQUEST")
            return
        }
        storageScope.launch {
            try {
                val removedPeer = synchronized(lock) {
                    peerOrder.remove(id)
                    peers.remove(id)
                }
                removedPeer?.close("Computer removed")
                val removedDeviceId = credentialStore.remove(id)
                if (removedDeviceId != null) {
                    snapshotSaver.forget(removedDeviceId)
                    runCatching { snapshotCache.remove(removedDeviceId) }
                    runCatching { notifier.clearComputer(id) }
                }
                val store = credentialStore.readStore()
                primaryComputerId = store.activeId ?: synchronized(lock) { peerOrder.firstOrNull() }
                if (peers.isEmpty()) {
                    LumeRealtimeService.stop(context)
                    lastLiveNotificationFingerprint = ""
                    LumeRealtimeService.cancelLiveNotification(context)
                } else {
                    syncForegroundLiveNotification(force = true)
                }
                resolveOnMain(call, JSObject().put("removed", removedDeviceId != null))
            } catch (error: Exception) {
                rejectOnMain(call, "Could not remove the saved computer.", "CREDENTIALS_UNAVAILABLE", error)
            }
        }
    }

    @PluginMethod
    fun updateConnectionMetadata(call: PluginCall) {
        val deviceId = call.getString("deviceId")?.trim()?.takeIf(String::isNotEmpty)
        if (deviceId == null) {
            call.resolve(JSObject().put("updated", false))
            return
        }
        val desktopName = call.getString("desktopName")?.trim()?.takeIf(String::isNotEmpty)
        val desktopId = call.getString("desktopId")?.trim()?.takeIf(String::isNotEmpty)
        val deviceName = call.getString("deviceName")?.trim()?.takeIf(String::isNotEmpty)
        storageScope.launch {
            val updated = runCatching {
                credentialStore.updateMetadata(deviceId, desktopName, desktopId, deviceName)
            }.getOrDefault(false)
            if (updated) {
                val refreshed = credentialStore.readStore().profiles.firstOrNull { it.deviceId == deviceId }
                if (refreshed != null) {
                    peers[refreshed.id]?.updateCredentials(refreshed)
                }
                syncForegroundLiveNotification(force = false)
            }
            resolveOnMain(call, JSObject().put("updated", updated))
        }
    }

    @PluginMethod
    fun setAutoConnect(call: PluginCall) {
        val enabled = call.getBoolean("enabled") ?: true
        storageScope.launch {
            runCatching { credentialStore.setAutoConnect(enabled) }
            resolveOnMain(call, JSObject().put("autoConnect", enabled))
        }
    }

    @PluginMethod
    fun disconnect(call: PluginCall) {
        disconnectAllInternal(stopBackgroundService = true)
        storageScope.launch {
            runCatching { credentialStore.selectActive(null) }
            resolveOnMain(call, statusPayload())
        }
    }

    @PluginMethod
    fun getStatus(call: PluginCall) {
        call.resolve(statusPayload())
    }

    @PluginMethod
    fun setMonitoringPreferences(call: PluginCall) {
        val notificationsEnabled = call.getBoolean("notificationsEnabled") ?: false
        val backgroundEnabled = call.getBoolean("backgroundEnabled") ?: false
        val biometricEnabled = if (call.data.has("biometricEnabled")) {
            call.getBoolean("biometricEnabled")
        } else {
            null
        }
        LumeNativePreferences.update(
            context,
            notificationsEnabled = notificationsEnabled,
            backgroundEnabled = backgroundEnabled,
            biometricEnabled = biometricEnabled,
        )
        if (appInForeground || !notificationsEnabled || !backgroundEnabled || peers.isEmpty()) {
            LumeRealtimeService.stop(context)
        }
        syncForegroundLiveNotification(force = true)
        call.resolve(statusPayload())
    }

    @PluginMethod
    fun consumePendingSession(call: PluginCall) {
        val target = extractSessionTargetFromIntent(activity?.intent)
        val result = JSObject()
        if (target != null) {
            result.put("sessionId", target.first)
            if (target.second != null) result.put("computerId", target.second)
        }
        call.resolve(result)
    }

    override fun handleOnNewIntent(intent: Intent) {
        super.handleOnNewIntent(intent)
        val target = extractSessionTargetFromIntent(intent) ?: return
        val payload = JSONObject().put("sessionId", target.first)
        if (target.second != null) payload.put("computerId", target.second)
        emit("openSession", payload)
    }

    @PluginMethod
    fun getStoredConnection(call: PluginCall) {
        storageScope.launch {
            try {
                val store = credentialStore.readStore()
                val credentials = store.activeProfile()
                val result = JSObject()
                result.put("paired", credentials != null)
                result.put("autoConnect", store.autoConnect)
                result.put("hasSaved", store.profiles.isNotEmpty())
                result.put("monitoredIds", JSONArray(store.monitoredProfiles().map { it.id }))
                if (credentials != null) {
                    result.put("id", credentials.id)
                    if (credentials.name != null) result.put("desktopName", credentials.name)
                    if (credentials.deviceName != null) result.put("deviceName", credentials.deviceName)
                    result.put("gateway", credentials.gateway)
                    if (credentials.desktopId != null) result.put("desktopId", credentials.desktopId)
                    result.put("deviceId", credentials.deviceId)
                    if (credentials.relayUrl != null) result.put("relayUrl", credentials.relayUrl)
                    if (credentials.relayRoom != null) result.put("relayRoom", credentials.relayRoom)
                }
                resolveOnMain(call, result)
            } catch (error: Exception) {
                rejectOnMain(call, "The stored Lume connection could not be read.", "CREDENTIALS_UNAVAILABLE", error)
            }
        }
    }

    @PluginMethod
    fun clearCredentials(call: PluginCall) {
        disconnectAllInternal(stopBackgroundService = true)
        storageScope.launch {
            try {
                credentialStore.clear()
                snapshotSaver.forget()
                snapshotCache.clear()
                notifier.clear()
                resolveOnMain(call, statusPayload())
            } catch (error: Exception) {
                rejectOnMain(call, "The stored Lume connection could not be cleared.", "CREDENTIALS_UNAVAILABLE", error)
            }
        }
    }

    @PluginMethod
    fun getSnapshot(call: PluginCall) {
        val computerId = call.getString("computerId")?.trim()?.takeIf(String::isNotEmpty)
        val peer = resolvePeer(computerId)
        val result = JSObject()
        result.put("computerId", peer?.id ?: JSONObject.NULL)
        val state = peer?.snapshotState
        result.put("snapshot", state?.snapshot ?: JSONObject.NULL)
        result.put("revision", state?.revision ?: 0L)
        call.resolve(result)
    }

    @PluginMethod
    fun sendCommand(pluginCall: PluginCall) {
        val command = pluginCall.getObject("command")
        val computerId = pluginCall.getString("computerId")?.trim()?.takeIf(String::isNotEmpty)
        val peer = resolvePeer(computerId)
        if (command == null || peer == null) {
            pluginCall.reject("Lume is not connected.", "NOT_CONNECTED")
            return
        }
        dispatchPeerRequest(pluginCall, peer, "POST", "/api/v1/commands", command)
    }

    @PluginMethod
    fun request(pluginCall: PluginCall) {
        val computerId = pluginCall.getString("computerId")?.trim()?.takeIf(String::isNotEmpty)
        val peer = resolvePeer(computerId)
        val method = (pluginCall.getString("method", "GET") ?: "GET").uppercase()
        val path = pluginCall.getString("path") ?: ""
        val body = pluginCall.getObject("body") ?: JSONObject()
        if (peer == null) {
            pluginCall.reject("Lume is not connected.", "NOT_CONNECTED")
            return
        }
        if (method !in setOf("GET", "POST") || !isAllowedApiPath(path)) {
            pluginCall.reject("The native request is not allowed.", "INVALID_REQUEST")
            return
        }
        dispatchPeerRequest(pluginCall, peer, method, path, body)
    }

    private fun dispatchPeerRequest(
        pluginCall: PluginCall,
        peer: LumePeerConnection,
        method: String,
        path: String,
        body: JSONObject,
    ) {
        peer.sendSecureRequest(
            method = method,
            path = path,
            requestBody = body,
            onSuccess = { responseBody ->
                resolveOnMain(pluginCall, JSObject(responseBody.toString()))
            },
            onFailure = { _, message, code ->
                rejectOnMain(pluginCall, message, code ?: "REQUEST_FAILED")
            },
        )
    }

    private suspend fun syncConnectionsFromProfiles(
        profiles: List<LumeStoredCredentials>,
        call: PluginCall,
    ) {
        val desiredIds = profiles.map { it.id }.toSet()
        val toClose = mutableListOf<LumePeerConnection>()
        val toStart = mutableListOf<LumePeerConnection>()

        synchronized(lock) {
            peerOrder.clear()
            for (profile in profiles) peerOrder.add(profile.id)
            for ((id, peer) in peers) {
                if (id !in desiredIds) toClose.add(peer)
            }
            for (peer in toClose) peers.remove(peer.id)
            for (profile in profiles) {
                val existing = peers[profile.id]
                if (existing != null &&
                    existing.credentials.deviceId == profile.deviceId &&
                    existing.credentials.gateway == profile.gateway &&
                    existing.credentials.relayRoom == profile.relayRoom
                ) {
                    existing.updateCredentials(profile)
                    if (existing.connectionState == "disconnected") toStart.add(existing)
                    continue
                }
                existing?.let { toClose.add(it) }
                val created = createPeer(profile)
                peers[profile.id] = created
                toStart.add(created)
            }
        }

        for (peer in toClose) {
            peer.close("Computer unselected")
        }

        for (peer in toStart) {
            restoreCachedSnapshot(peer)
        }

        for (peer in toStart) {
            peer.start(preferRelay = !peer.credentials.hasGateway)
        }
        if (appInForeground) {
            LumeRealtimeService.stop(context)
            syncForegroundLiveNotification(force = true)
        } else {
            keepInBackground()
        }

        val result = statusPayload()
        result.put("credentialsStored", true)
        resolveOnMain(call, result)
    }

    private fun createPeer(profile: LumeStoredCredentials): LumePeerConnection {
        return LumePeerConnection(
            context = context.applicationContext,
            initialCredentials = profile,
            client = client,
            relayClient = relayClient,
            scheduler = scheduler,
            scope = storageScope,
            discovery = discovery,
            syncRelayOverLanOnHello = true,
            listener = object : LumePeerListener {
                override fun onStateChanged(
                    peer: LumePeerConnection,
                    state: String,
                    transport: String,
                    reason: String?,
                    attempt: Int,
                    retryInMs: Long?,
                ) {
                    emitPeerState(peer, reason, attempt, retryInMs)
                    syncForegroundLiveNotification()
                }

                override fun onSnapshot(peer: LumePeerConnection, snapshot: JSONObject, sequence: Long) {
                    val multi = peers.size > 1
                    notifier.observe(
                        snapshot = snapshot,
                        computerId = peer.id,
                        computerName = peer.displayName(),
                        showComputerName = multi,
                    )
                    syncForegroundLiveNotification()
                    snapshotSaver.offer(peer.credentials.deviceId, snapshot)
                    if (appInForeground) emitSnapshot(peer, sequence)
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
                    syncForegroundLiveNotification()
                    snapshotSaver.offer(peer.credentials.deviceId, snapshot)
                    if (!appInForeground) return
                    shownRevisions[peer.id] = peer.snapshotState.revision
                    emit(
                        "sessionDelta",
                        JSONObject()
                            .put("computerId", peer.id)
                            .put("isPrimary", peer.id == primaryComputerId)
                            .put("events", events ?: JSONArray())
                            .put("cached", false)
                            .put("snapshot", snapshot),
                    )
                }

                override fun onPatch(
                    peer: LumePeerConnection,
                    patch: JSONObject,
                    state: LumeSnapshotState,
                    events: JSONArray?,
                ) {
                    val snapshot = state.snapshot ?: return
                    notifier.observeEvents(events)
                    notifier.observe(
                        snapshot = snapshot,
                        computerId = peer.id,
                        computerName = peer.displayName(),
                        showComputerName = peers.size > 1,
                    )
                    syncForegroundLiveNotification()
                    snapshotSaver.offer(peer.credentials.deviceId, snapshot)
                    if (!appInForeground) return
                    // The page gets the changes, not every conversation again.
                    shownRevisions[peer.id] = state.revision
                    emit(
                        "sessionPatch",
                        JSONObject()
                            .put("computerId", peer.id)
                            .put("isPrimary", peer.id == primaryComputerId)
                            .put("baseRevision", state.revision - 1)
                            .put("revision", state.revision)
                            .put("events", events ?: JSONArray())
                            .put("patch", patch),
                    )
                }

                override fun onStreamError(
                    peer: LumePeerConnection,
                    code: String,
                    message: String,
                    retryable: Boolean,
                ) {
                    emit(
                        "streamError",
                        JSONObject()
                            .put("computerId", peer.id)
                            .put("isPrimary", peer.id == primaryComputerId)
                            .put("code", code)
                            .put("message", message)
                            .put("retryable", retryable),
                    )
                }

                override fun onDeviceRevoked(peer: LumePeerConnection) {
                    val wasPrimary = peer.id == primaryComputerId
                    synchronized(lock) {
                        peers.remove(peer.id)
                        peerOrder.remove(peer.id)
                        if (wasPrimary) primaryComputerId = peerOrder.firstOrNull()
                    }
                    storageScope.launch {
                        runCatching { credentialStore.markRevoked(peer.credentials.deviceId) }
                        snapshotSaver.forget(peer.credentials.deviceId)
                        runCatching { snapshotCache.remove(peer.credentials.deviceId) }
                        runCatching { notifier.clearComputer(peer.id) }
                    }
                    syncForegroundLiveNotification(force = true)
                    emit(
                        "streamError",
                        JSONObject()
                            .put("computerId", peer.id)
                            .put("isPrimary", wasPrimary)
                            .put("code", "authentication_failed")
                            .put("profileId", peer.id)
                            .put("deviceId", peer.credentials.deviceId)
                            .put("message", "This device was revoked on your computer. Scan a new QR code to pair again.")
                            .put("retryable", false),
                    )
                }

                override fun onCredentialsUpdated(peer: LumePeerConnection, updated: LumeStoredCredentials) {
                    storageScope.launch {
                        runCatching { credentialStore.upsert(updated, setActive = false) }
                    }
                }

                override fun onNodePresence(peer: LumePeerConnection, online: Boolean) {
                    if (!online) {
                        emitPeerState(peer, "Desktop offline on Relay.")
                    }
                    syncForegroundLiveNotification()
                }
            },
        )
    }

    override fun handleOnResume() {
        super.handleOnResume()
        synchronized(lock) {
            releaseFuture?.cancel(false)
            releaseFuture = null
        }
        appInForeground = true
        LumeRealtimeService.stop(context)
        val activePeers = synchronized(lock) { peers.values.toList() }
        for (peer in activePeers) {
            if (peer.connectionState !in setOf("connecting", "authenticating", "connected")) {
                peer.start(preferRelay = !peer.credentials.hasGateway)
            } else {
                peer.checkAlive()
            }
        }
        storageScope.launch {
            // What came in while the page was out of sight.
            for (peer in activePeers) {
                if (shownRevisions[peer.id] != peer.snapshotState.revision) emitSnapshot(peer, 0)
            }
        }
        syncForegroundLiveNotification(force = true)
    }

    override fun handleOnPause() {
        appInForeground = false
        keepInBackground()
        super.handleOnPause()
    }

    override fun handleOnDestroy() {
        appInForeground = false
        disconnectAllInternal(stopBackgroundService = false)
        storageScope.cancel()
        snapshotCache.close()
        scheduler.shutdownNow()
        client.dispatcher.executorService.shutdown()
        client.connectionPool.evictAll()
        LumeRealtimeService.takeOver()
        super.handleOnDestroy()
    }

    /**
     * The connections stay as they are: with the monitoring on, for as long as it runs; without it, for a while, so that
     * a look at another app costs nothing.
     */
    private fun keepInBackground() {
        if (synchronized(lock) { peers.isEmpty() }) return
        if (
            !LumeNativePreferences.notificationsEnabled(context) ||
            !LumeNativePreferences.backgroundEnabled(context)
        ) {
            releaseLater()
            return
        }
        LumeRealtimeService.start(context).onFailure { error ->
            LumeNativePreferences.update(
                context,
                notificationsEnabled = LumeNativePreferences.notificationsEnabled(context),
                backgroundEnabled = false,
            )
            releaseLater()
            emit(
                "streamError",
                JSONObject()
                    .put("code", "background_service_unavailable")
                    .put("message", error.message ?: "Android could not start background monitoring.")
                    .put("retryable", true),
            )
        }
    }

    private fun releaseLater() {
        synchronized(lock) {
            releaseFuture?.cancel(false)
            releaseFuture = scheduler.schedule(
                {
                    if (!appInForeground) {
                        for (peer in synchronized(lock) { peers.values.toList() }) {
                            peer.close("Lume Mobile moved to background")
                        }
                    }
                },
                BACKGROUND_GRACE_SECONDS,
                TimeUnit.SECONDS,
            )
        }
    }

    private fun disconnectAllInternal(stopBackgroundService: Boolean = true) {
        val currentPeers: List<LumePeerConnection>
        synchronized(lock) {
            currentPeers = peers.values.toList()
            peers.clear()
            peerOrder.clear()
            primaryComputerId = null
        }
        for (peer in currentPeers) {
            peer.close("Lume Mobile disconnected")
        }
        if (stopBackgroundService) {
            LumeRealtimeService.stop(context)
            lastLiveNotificationFingerprint = ""
            LumeRealtimeService.cancelLiveNotification(context)
        }
        emit(
            "connectionChanged",
            JSONObject()
                .put("available", true)
                .put("status", "disconnected")
                .put("transport", "lan")
                .put("reconnectAttempt", 0)
                .put("isPrimary", true),
        )
    }

    private fun resolvePeer(computerId: String?): LumePeerConnection? {
        if (!computerId.isNullOrBlank()) {
            return peers[computerId]
        }
        primaryComputerId?.let { peers[it] }?.let { return it }
        return synchronized(lock) { peerOrder.firstOrNull()?.let { peers[it] } ?: peers.values.firstOrNull() }
    }

    private fun syncForegroundLiveNotification(force: Boolean = false) {
        val orderedPeers = synchronized(lock) {
            peerOrder.mapNotNull { peers[it] }.ifEmpty { peers.values.toList() }
        }
        val enabled = LumeNativePreferences.notificationsEnabled(context) &&
            LumeNativePreferences.backgroundEnabled(context) &&
            orderedPeers.isNotEmpty()
        if (!enabled) {
            if (lastLiveNotificationFingerprint.isNotEmpty() || force) {
                lastLiveNotificationFingerprint = ""
                LumeRealtimeService.cancelLiveNotification(context)
            }
            return
        }
        if (
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.POST_NOTIFICATIONS,
            ) != PackageManager.PERMISSION_GRANTED
        ) {
            return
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
            connectionDetail = "",
            language = Locale.getDefault().language,
            quickActionsEnabled = !LumeNativePreferences.biometricEnabled(context),
        )
        if (!force && model.fingerprint == lastLiveNotificationFingerprint) return
        lastLiveNotificationFingerprint = model.fingerprint
        runCatching {
            LumeRealtimeService.ensureServiceChannel(context)
            val notification = LumeLiveNotificationBuilder.build(
                context = context.applicationContext,
                channelId = LumeRealtimeService.SERVICE_CHANNEL_ID,
                notificationId = LumeRealtimeService.NOTIFICATION_ID,
                model = model,
            )
            context.applicationContext
                .getSystemService(NotificationManager::class.java)
                ?.notify(LumeRealtimeService.NOTIFICATION_ID, notification)
        }
    }

    private fun emitSnapshot(peer: LumePeerConnection, sequence: Long) {
        val state = peer.snapshotState
        val snapshot = state.snapshot ?: return
        // Until it is connected again, this is only the last state it had.
        val cached = peer.connectionState != "connected"
        shownRevisions[peer.id] = state.revision
        emit(
            "sessionSnapshot",
            JSONObject()
                .put("computerId", peer.id)
                .put("revision", state.revision)
                .put("isPrimary", peer.id == primaryComputerId)
                .put("sequence", sequence)
                .put("cached", cached)
                .put("snapshot", snapshot),
        )
    }

    private suspend fun restoreCachedSnapshot(peer: LumePeerConnection) {
        val cached = snapshotCache.read(peer.credentials.deviceId) ?: return
        val snapshot = runCatching { JSONObject(cached.json) }.getOrNull() ?: return
        peer.seedSnapshot(snapshot)
        shownRevisions[peer.id] = peer.snapshotState.revision
        emit(
            "sessionSnapshot",
            JSONObject()
                .put("computerId", peer.id)
                .put("isPrimary", peer.id == primaryComputerId)
                .put("sequence", 0)
                .put("cached", true)
                .put("cachedAt", cached.updatedAt)
                .put("revision", peer.snapshotState.revision)
                .put("snapshot", snapshot),
        )
    }

    private fun extractSessionTargetFromIntent(intent: Intent?): Pair<String, String?>? {
        if (intent == null || intent.action != MainActivity.ACTION_OPEN_SESSION) return null
        val sessionId = intent.getStringExtra(MainActivity.EXTRA_SESSION_ID)
            ?.trim()
            ?.takeIf(String::isNotEmpty)
        val computerId = intent.getStringExtra(MainActivity.EXTRA_COMPUTER_ID)
            ?.trim()
            ?.takeIf(String::isNotEmpty)
        intent.action = null
        intent.removeExtra(MainActivity.EXTRA_SESSION_ID)
        intent.removeExtra(MainActivity.EXTRA_COMPUTER_ID)
        return sessionId?.let { it to computerId }
    }

    private fun savedConnectionJson(credentials: LumeStoredCredentials): JSONObject = JSONObject()
        .put("id", credentials.id)
        .put("name", credentials.name ?: JSONObject.NULL)
        .put("deviceName", credentials.deviceName ?: JSONObject.NULL)
        .put("gateway", credentials.gateway)
        .put("desktopId", credentials.desktopId ?: JSONObject.NULL)
        .put("deviceId", credentials.deviceId)
        .put("relayUrl", credentials.relayUrl ?: JSONObject.NULL)
        .put("relayRoom", credentials.relayRoom ?: JSONObject.NULL)
        .put("lastConnectedAt", credentials.lastConnectedAt)
        .put("revoked", credentials.revoked)

    private fun statusPayload(): JSObject {
        val primary = resolvePeer(null)
        val orderedPeers = synchronized(lock) {
            peerOrder.mapNotNull { peers[it] }.ifEmpty { peers.values.toList() }
        }
        val computersArray = JSONArray()
        for (peer in orderedPeers) {
            computersArray.put(
                JSONObject()
                    .put("id", peer.id)
                    .put("status", peer.connectionState)
                    .put("transport", peer.activeTransport)
                    .put("reconnectAttempt", peer.reconnectAttempt),
            )
        }
        val result = JSObject()
        result.put("available", true)
        result.put("status", primary?.connectionState ?: "disconnected")
        result.put("transport", primary?.activeTransport ?: "lan")
        result.put("reconnectAttempt", primary?.reconnectAttempt ?: 0)
        result.put("activeId", primaryComputerId ?: JSONObject.NULL)
        result.put("monitoredIds", JSONArray(orderedPeers.map { it.id }))
        result.put("computers", computersArray)
        result.put("notificationsEnabled", LumeNativePreferences.notificationsEnabled(context))
        result.put("backgroundEnabled", LumeNativePreferences.backgroundEnabled(context))
        return result
    }

    private fun emitPeerState(
        peer: LumePeerConnection,
        reason: String? = null,
        attempt: Int = peer.reconnectAttempt,
        retryInMs: Long? = null,
    ) {
        val payload = JSONObject()
            .put("available", true)
            .put("computerId", peer.id)
            .put("isPrimary", peer.id == primaryComputerId)
            .put("status", peer.connectionState)
            .put("transport", peer.activeTransport)
            .put("reconnectAttempt", attempt)
        if (!reason.isNullOrBlank()) payload.put("reason", reason)
        if (retryInMs != null) payload.put("retryInMs", retryInMs)
        emit("connectionChanged", payload)
    }

    private fun emit(event: String, payload: JSONObject) {
        val data = JSObject(payload.toString())
        bridge.executeOnMainThread { notifyListeners(event, data) }
    }

    private fun resolveOnMain(call: PluginCall, value: JSObject) {
        bridge.executeOnMainThread { call.resolve(value) }
    }

    private fun rejectOnMain(
        call: PluginCall,
        message: String,
        code: String,
        error: Exception? = null,
    ) {
        bridge.executeOnMainThread {
            if (error == null) call.reject(message, code) else call.reject(message, code, error)
        }
    }

    private fun validateCredentials(config: LumeStoredCredentials) {
        if (!config.hasGateway && !config.hasRelay) {
            throw IllegalArgumentException("The stored Lume connection has neither a local gateway nor a Relay.")
        }
        if (config.hasGateway) {
            val uri = runCatching { URI(config.gateway) }
                .getOrElse { throw IllegalArgumentException("The gateway address is invalid.") }
            if (
                uri.scheme?.lowercase() !in setOf("http", "https") ||
                uri.host.isNullOrBlank() ||
                (uri.scheme.equals("http", ignoreCase = true) && !isLocalNetworkHost(uri.host))
            ) {
                throw IllegalArgumentException("The stored Lume gateway is invalid.")
            }
        }
        if (config.hasRelay) {
            if (!LumeRelayProtocol.isAllowedRelayUrl(config.relayUrl) || config.relayRoom!!.length !in 8..128) {
                throw IllegalArgumentException("The stored Lume Relay configuration is invalid.")
            }
        }
        if (
            (config.desktopId != null && config.desktopId.length !in 8..128) ||
            config.deviceId.isBlank() ||
            config.deviceId.length > 128 ||
            config.token.isBlank() ||
            config.token.length > 256
        ) {
            throw IllegalArgumentException("The stored Lume connection is invalid.")
        }
    }

    private fun isLocalNetworkHost(host: String): Boolean {
        val normalized = host.trim().trim('[', ']').lowercase()
        if (normalized == "localhost" || normalized.endsWith(".local")) return true
        return runCatching {
            val addresses = InetAddress.getAllByName(normalized)
            addresses.isNotEmpty() && addresses.all(::isLocalNetworkAddress)
        }.getOrDefault(false)
    }

    private fun isLocalNetworkAddress(address: InetAddress): Boolean {
        if (address.isLoopbackAddress || address.isSiteLocalAddress || address.isLinkLocalAddress) return true
        val bytes = address.address
        return bytes.size == 16 && (bytes[0].toInt() and 0xfe) == 0xfc
    }

    private fun isAllowedApiPath(path: String): Boolean {
        if (!path.startsWith("/api/v1/")) return false
        return path.substringBefore('?') !in setOf(
            "/api/v1/pair",
            "/api/v1/pair-secure",
            "/api/v1/secure",
            LumePeerConnection.REALTIME_PATH,
        )
    }

    private companion object {
        const val BACKGROUND_GRACE_SECONDS = 30L
    }
}
