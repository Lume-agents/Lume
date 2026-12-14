package com.tulerws.lume.mobile

import android.Manifest
import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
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
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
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
import java.net.InetAddress
import java.net.URI
import java.security.SecureRandom
import java.util.Locale
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import kotlin.math.min

@CapacitorPlugin(name = "LumeNative")
class LumeNativePlugin : Plugin() {
    private data class ConnectionConfig(
        val id: String,
        val name: String? = null,
        val deviceName: String? = null,
        val gateway: String,
        val desktopId: String?,
        val deviceId: String,
        val token: String,
        val relayUrl: String? = null,
        val relayRoom: String? = null,
        val relaySeed: String? = null,
        val lastConnectedAt: Long = 0L,
    ) {
        val hasGateway: Boolean
            get() = gateway.startsWith("http")

        val hasRelay: Boolean
            get() = !relayUrl.isNullOrBlank() && !relayRoom.isNullOrBlank()
    }

    private val lock = Any()
    private val random = SecureRandom()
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

    @Volatile
    private var desiredConfig: ConnectionConfig? = null

    @Volatile
    private var socket: WebSocket? = null

    @Volatile
    private var relayConnection: LumeRelayConnection? = null

    @Volatile
    private var activeTransport: String = "lan"

    @Volatile
    private var connectionState = "disconnected"

    @Volatile
    private var latestSnapshot: JSONObject? = null

    @Volatile
    private var appInForeground = true

    @Volatile
    private var lastLiveNotificationFingerprint = ""

    private var connectionGeneration = 0L
    private var reconnectAttempt = 0
    private var reconnectFuture: ScheduledFuture<*>? = null
    private var streamNonce: String? = null
    private var receivedSequence = 0L
    private var discoveryInProgress = false
    private var lastDiscoveryAt = 0L
    private var relaySyncDoneForGeneration = -1L
    private lateinit var credentialStore: LumeCredentialStore
    private lateinit var snapshotCache: LumeSnapshotCache
    private lateinit var discovery: LumeDiscovery
    private lateinit var notifier: LumeAgentNotifier

    override fun load() {
        credentialStore = LumeCredentialStore(context.applicationContext)
        snapshotCache = LumeSnapshotCache(context.applicationContext)
        discovery = LumeDiscovery(context.applicationContext)
        notifier = LumeAgentNotifier(context.applicationContext)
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
            call.reject(
                "DeviceId and token must be supplied together.",
                "INVALID_CONNECTION",
            )
            return
        }
        storageScope.launch {
            try {
                val config = if (hasIdentity) {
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
                    withSeed.toConnectionConfig()
                    val saved = credentialStore.upsert(withSeed, setActive = true)
                    saved.toConnectionConfig()
                } else {
                    val stored = credentialStore.read()
                        ?: throw IllegalStateException("This phone is not paired with Lume.")
                    val (withSeed, _) = LumeRelayProtocol.ensureSeed(stored)
                    if (withSeed != stored) {
                        runCatching { credentialStore.upsert(withSeed, setActive = true) }
                    }
                    withSeed.toConnectionConfig()
                }
                restoreCachedSnapshot(config)
                if (appInForeground) {
                    LumeRealtimeService.stop(context)
                    beginConnection(config, call)
                } else {
                    prepareBackgroundConnection(config, call)
                }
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
                if (withSeed != selected) {
                    runCatching { credentialStore.upsert(withSeed, setActive = true) }
                }
                val config = withSeed.toConnectionConfig()
                restoreCachedSnapshot(config)
                if (appInForeground) {
                    LumeRealtimeService.stop(context)
                    beginConnection(config, call)
                } else {
                    prepareBackgroundConnection(config, call)
                }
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
                result.put("connections", connections)
                resolveOnMain(call, result)
            } catch (error: Exception) {
                rejectOnMain(
                    call,
                    "Saved computers could not be read.",
                    "CREDENTIALS_UNAVAILABLE",
                    error,
                )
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
                val result = JSObject()
                result.put("updated", updated)
                resolveOnMain(call, result)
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
                val wasActive = synchronized(lock) { desiredConfig?.id == id }
                if (wasActive) disconnectInternal()
                val removedDeviceId = credentialStore.remove(id)
                if (wasActive && removedDeviceId != null) {
                    runCatching { snapshotCache.clear() }
                    runCatching { notifier.clear() }
                }
                val result = JSObject()
                result.put("removed", removedDeviceId != null)
                resolveOnMain(call, result)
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

    private fun beginConnection(config: ConnectionConfig, call: PluginCall) {
        val generation: Long
        synchronized(lock) {
            if (desiredConfig == config && connectionState in setOf("connecting", "authenticating", "connected")) {
                resolveOnMain(call, statusPayload())
                return
            }
            connectionGeneration += 1
            generation = connectionGeneration
            desiredConfig = config
            reconnectAttempt = 0
            reconnectFuture?.cancel(false)
            reconnectFuture = null
            streamNonce = null
            receivedSequence = 0
            discoveryInProgress = false
            lastDiscoveryAt = 0
            socket?.cancel()
            socket = null
            relayConnection?.close()
            relayConnection = null
            connectionState = "connecting"
        }
        emitConnectionState()
        openConnection(config, generation, preferRelay = !config.hasGateway)
        val result = statusPayload()
        result.put("credentialsStored", true)
        resolveOnMain(call, result)
    }

    private fun prepareBackgroundConnection(config: ConnectionConfig, call: PluginCall) {
        synchronized(lock) {
            connectionGeneration += 1
            desiredConfig = config
            reconnectFuture?.cancel(false)
            reconnectFuture = null
            socket?.cancel()
            socket = null
            relayConnection?.close()
            relayConnection = null
            streamNonce = null
            receivedSequence = 0
            reconnectAttempt = 0
            discoveryInProgress = false
            lastDiscoveryAt = 0
            connectionState = "background"
        }
        val backgroundEnabled =
            LumeNativePreferences.notificationsEnabled(context) &&
                LumeNativePreferences.backgroundEnabled(context)
        val serviceFailure = if (backgroundEnabled) {
            LumeRealtimeService.start(context).exceptionOrNull()
        } else {
            LumeRealtimeService.stop(context)
            null
        }
        if (serviceFailure != null) {
            disableBackgroundMonitoring()
            resumeForegroundConnection(config, allowInBackground = true)
            emitBackgroundServiceError(serviceFailure)
        } else {
            emitConnectionState("Monitoring continues in the background.")
        }
        val result = statusPayload()
        result.put("credentialsStored", true)
        resolveOnMain(call, result)
    }

    @PluginMethod
    fun disconnect(call: PluginCall) {
        disconnectInternal()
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
        LumeNativePreferences.update(
            context,
            notificationsEnabled = notificationsEnabled,
            backgroundEnabled = backgroundEnabled,
        )
        if (appInForeground || !notificationsEnabled || !backgroundEnabled || desiredConfig == null) {
            LumeRealtimeService.stop(context)
        }
        syncForegroundLiveNotification(force = true)
        call.resolve(statusPayload())
    }

    @PluginMethod
    fun consumePendingSession(call: PluginCall) {
        val sessionId = extractSessionIdFromIntent(activity?.intent)
        val result = JSObject()
        if (sessionId != null) {
            result.put("sessionId", sessionId)
        }
        call.resolve(result)
    }

    override fun handleOnNewIntent(intent: Intent) {
        super.handleOnNewIntent(intent)
        val sessionId = extractSessionIdFromIntent(intent) ?: return
        emit("openSession", JSONObject().put("sessionId", sessionId))
    }

    private fun extractSessionIdFromIntent(intent: Intent?): String? {
        if (intent == null || intent.action != MainActivity.ACTION_OPEN_SESSION) return null
        val sessionId = intent.getStringExtra(MainActivity.EXTRA_SESSION_ID)
            ?.trim()
            ?.takeIf(String::isNotEmpty)
        intent.action = null
        intent.removeExtra(MainActivity.EXTRA_SESSION_ID)
        return sessionId
    }

    private fun syncForegroundLiveNotification(force: Boolean = false) {
        val enabled = LumeNativePreferences.notificationsEnabled(context) &&
            LumeNativePreferences.backgroundEnabled(context) &&
            desiredConfig != null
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
        val online = connectionState == "connected"
        val badge = when {
            !online -> if (Locale.getDefault().language.lowercase().startsWith("pt")) "Reconectando" else "Reconnecting"
            activeTransport == "relay" -> "Relay"
            else -> "LAN"
        }
        val model = LumeLiveNotificationParser.build(
            snapshot = if (online) latestSnapshot else null,
            connectionDetail = if (online) "" else badge,
            connectionBadge = badge,
            isOnline = online,
            language = Locale.getDefault().language,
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
                if (credentials != null) {
                    result.put("id", credentials.id)
                    if (credentials.name != null) result.put("desktopName", credentials.name)
                    if (credentials.deviceName != null) result.put("deviceName", credentials.deviceName)
                    result.put("gateway", credentials.gateway)
                    if (credentials.desktopId != null) {
                        result.put("desktopId", credentials.desktopId)
                    }
                    result.put("deviceId", credentials.deviceId)
                    if (credentials.relayUrl != null) {
                        result.put("relayUrl", credentials.relayUrl)
                    }
                    if (credentials.relayRoom != null) {
                        result.put("relayRoom", credentials.relayRoom)
                    }
                }
                resolveOnMain(call, result)
            } catch (error: Exception) {
                rejectOnMain(
                    call,
                    "The stored Lume connection could not be read.",
                    "CREDENTIALS_UNAVAILABLE",
                    error,
                )
            }
        }
    }

    @PluginMethod
    fun clearCredentials(call: PluginCall) {
        disconnectInternal()
        storageScope.launch {
            try {
                credentialStore.clear()
                snapshotCache.clear()
                notifier.clear()
                resolveOnMain(call, statusPayload())
            } catch (error: Exception) {
                rejectOnMain(
                    call,
                    "The stored Lume connection could not be cleared.",
                    "CREDENTIALS_UNAVAILABLE",
                    error,
                )
            }
        }
    }

    @PluginMethod
    fun getSnapshot(call: PluginCall) {
        val result = JSObject()
        result.put("snapshot", latestSnapshot ?: JSONObject.NULL)
        call.resolve(result)
    }

    @PluginMethod
    fun sendCommand(pluginCall: PluginCall) {
        val command = pluginCall.getObject("command")
        val config = desiredConfig
        if (command == null || config == null) {
            pluginCall.reject("Lume is not connected.", "NOT_CONNECTED")
            return
        }
        performSecureRequest(
            pluginCall,
            config,
            "POST",
            "/api/v1/commands",
            command,
        )
    }

    @PluginMethod
    fun request(pluginCall: PluginCall) {
        val config = desiredConfig
        val method = (pluginCall.getString("method", "GET") ?: "GET").uppercase()
        val path = pluginCall.getString("path") ?: ""
        val body = pluginCall.getObject("body") ?: JSONObject()
        if (config == null) {
            pluginCall.reject("Lume is not connected.", "NOT_CONNECTED")
            return
        }
        if (method !in setOf("GET", "POST") || !isAllowedApiPath(path)) {
            pluginCall.reject("The native request is not allowed.", "INVALID_REQUEST")
            return
        }
        performSecureRequest(pluginCall, config, method, path, body)
    }

    private fun performSecureRequest(
        pluginCall: PluginCall,
        config: ConnectionConfig,
        method: String,
        path: String,
        requestBody: JSONObject,
    ) {
        val activeRelay = relayConnection
        val preferRelay = (activeRelay != null && activeRelay.isAuthenticated)
            || !config.hasGateway
            || (config.hasRelay && !isLocalNetworkAvailable())
        if (preferRelay) {
            if (activeRelay != null && activeRelay.isAuthenticated) {
                sendSecureRequestOverRelay(activeRelay, pluginCall, method, path, requestBody)
                return
            }
            storageScope.launch {
                val deadline = System.currentTimeMillis() + 7_500L
                while (System.currentTimeMillis() < deadline) {
                    val ready = relayConnection
                    if (ready != null && ready.isAuthenticated) {
                        sendSecureRequestOverRelay(ready, pluginCall, method, path, requestBody)
                        return@launch
                    }
                    if (desiredConfig != config) break
                    delay(80)
                }
                val stillConnecting = connectionState in setOf("connecting", "authenticating", "reconnecting")
                rejectOnMain(
                    pluginCall,
                    if (stillConnecting) "Still connecting via Relay…" else "Relay is not connected yet.",
                    if (stillConnecting) "RELAY_CONNECTING" else "REQUEST_FAILED",
                )
            }
            return
        }
        val requestNonce = randomValue(16)
        val payload = JSONObject()
            .put("method", method)
            .put("path", path)
            .put("body", requestBody)
            .put("timestamp", System.currentTimeMillis())
            .put("requestNonce", requestNonce)
        val encrypted = encrypt(
            transportKey(config.token),
            payload.toString(),
            "lume-secure-request-v1",
        )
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
                val fallbackRelay = relayConnection
                if (fallbackRelay != null && fallbackRelay.isAuthenticated) {
                    sendSecureRequestOverRelay(fallbackRelay, pluginCall, method, path, requestBody)
                } else {
                    rejectOnMain(pluginCall, e.message ?: "The request could not be sent.", "REQUEST_FAILED", e)
                }
            }

            override fun onResponse(call: Call, response: Response) {
                response.use {
                    try {
                        val outer = JSONObject(response.body.string())
                        if (!response.isSuccessful) {
                            val outerCode = outer.optJSONObject("error")?.optString("code")
                            if (response.code == 401 && outerCode in PERMANENT_AUTH_ERROR_CODES) {
                                markDeviceRevoked(config)
                            }
                            val message = outer.optJSONObject("error")?.optString("message")
                                ?: "Lume returned ${response.code}."
                            rejectOnMain(pluginCall, message, "REQUEST_FAILED")
                            return
                        }
                        val decoded = decrypt(
                            transportKey(config.token),
                            LumeEncryptedEnvelope(
                                outer.getString("nonce"),
                                outer.getString("ciphertext"),
                            ),
                            "lume-secure-response-v1:$requestNonce",
                        )
                        val secureResponse = JSONObject(decoded)
                        val status = secureResponse.optInt("status", 500)
                        val responseBody = secureResponse.optJSONObject("body") ?: JSONObject()
                        if (status !in 200..299) {
                            val innerCode = responseBody.optJSONObject("error")?.optString("code")
                            if (status == 401 && innerCode in PERMANENT_AUTH_ERROR_CODES) {
                                markDeviceRevoked(config)
                            }
                            val message = responseBody.optJSONObject("error")?.optString("message")
                                ?: "Lume returned $status."
                            rejectOnMain(pluginCall, message, "REQUEST_FAILED")
                            return
                        }
                        resolveOnMain(pluginCall, JSObject(responseBody.toString()))
                    } catch (error: Exception) {
                        rejectOnMain(pluginCall, "The Lume response was invalid.", "REQUEST_FAILED", error)
                    }
                }
            }
        })
    }

    private fun sendSecureRequestOverRelay(
        relay: LumeRelayConnection,
        pluginCall: PluginCall,
        method: String,
        path: String,
        requestBody: JSONObject,
    ) {
        relay.sendSecureRequest(
            method = method,
            path = path,
            body = requestBody,
            onSuccess = { responseBody ->
                resolveOnMain(pluginCall, JSObject(responseBody.toString()))
            },
            onFailure = { status, message, code ->
                if (status == 401 && code in PERMANENT_AUTH_ERROR_CODES) markDeviceRevoked()
                rejectOnMain(pluginCall, message, "REQUEST_FAILED")
            },
        )
    }

    override fun handleOnResume() {
        super.handleOnResume()
        appInForeground = true
        LumeRealtimeService.stop(context)
        desiredConfig?.let { config ->
            resumeForegroundConnection(config)
            maybeReturnToLan(config)
        }
        syncForegroundLiveNotification(force = true)
    }

    private fun maybeReturnToLan(config: ConnectionConfig) {
        if (!config.hasGateway || !isLocalNetworkAvailable()) return
        val generation = synchronized(lock) {
            if (activeTransport != "relay" || relayConnection?.isAuthenticated != true) return
            connectionGeneration
        }
        storageScope.launch {
            val reachable = runCatching { probeGateway(config) }.getOrDefault(false)
            if (!reachable) return@launch
            val nextGeneration: Long
            val current: ConnectionConfig
            synchronized(lock) {
                if (!isCurrentLocked(config, generation) || activeTransport != "relay") return@launch
                current = desiredConfig ?: config
                connectionGeneration += 1
                nextGeneration = connectionGeneration
                reconnectAttempt = 0
                reconnectFuture?.cancel(false)
                reconnectFuture = null
                relayConnection?.close()
                relayConnection = null
                streamNonce = null
                receivedSequence = 0
                activeTransport = "lan"
            }
            openSocket(current, nextGeneration)
        }
    }

    private fun isLocalNetworkAvailable(): Boolean = runCatching {
        val cm = context.applicationContext.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            ?: return true
        val active = cm.activeNetwork ?: return true
        val caps = cm.getNetworkCapabilities(active) ?: return true
        caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ||
            caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
    }.getOrDefault(true)

    override fun handleOnPause() {
        appInForeground = false
        handoffToBackground()
        super.handleOnPause()
    }

    override fun handleOnDestroy() {
        appInForeground = false
        handoffToBackground()
        disconnectInternal(stopBackgroundService = false)
        storageScope.cancel()
        snapshotCache.close()
        scheduler.shutdownNow()
        client.dispatcher.executorService.shutdown()
        client.connectionPool.evictAll()
        super.handleOnDestroy()
    }

    private fun handoffToBackground() {
        val config = suspendForegroundConnection() ?: return
        if (
            !LumeNativePreferences.notificationsEnabled(context) ||
            !LumeNativePreferences.backgroundEnabled(context)
        ) {
            return
        }
        LumeRealtimeService.start(context).onFailure { error ->
            disableBackgroundMonitoring()
            if (!appInForeground) {
                resumeForegroundConnection(config, allowInBackground = true)
            }
            emitBackgroundServiceError(error)
        }
    }

    private fun emitBackgroundServiceError(error: Throwable) {
        emit(
            "streamError",
            JSONObject()
                .put("code", "background_service_unavailable")
                .put(
                    "message",
                    error.message ?: "Android could not start background monitoring.",
                )
                .put("retryable", true),
        )
    }

    private fun disableBackgroundMonitoring() {
        LumeNativePreferences.update(
            context,
            notificationsEnabled = LumeNativePreferences.notificationsEnabled(context),
            backgroundEnabled = false,
        )
    }

    private fun suspendForegroundConnection(): ConnectionConfig? {
        val config = synchronized(lock) {
            val current = desiredConfig ?: return null
            connectionGeneration += 1
            reconnectFuture?.cancel(false)
            reconnectFuture = null
            socket?.close(1000, "Lume Mobile moved to background")
            socket = null
            relayConnection?.close()
            relayConnection = null
            streamNonce = null
            receivedSequence = 0
            reconnectAttempt = 0
            discoveryInProgress = false
            lastDiscoveryAt = 0
            connectionState = "background"
            current
        }
        emitConnectionState("Monitoring continues in the background.")
        return config
    }

    private fun resumeForegroundConnection(
        config: ConnectionConfig,
        allowInBackground: Boolean = false,
    ) {
        val generation: Long
        synchronized(lock) {
            if (
                (!allowInBackground && !appInForeground) ||
                desiredConfig != config ||
                connectionState in setOf("connecting", "authenticating", "connected")
            ) {
                return
            }
            connectionGeneration += 1
            generation = connectionGeneration
            reconnectAttempt = 0
            reconnectFuture?.cancel(false)
            reconnectFuture = null
            streamNonce = null
            receivedSequence = 0
            discoveryInProgress = false
            lastDiscoveryAt = 0
            socket?.cancel()
            socket = null
            relayConnection?.close()
            relayConnection = null
            connectionState = "connecting"
        }
        emitConnectionState()
        openConnection(config, generation, preferRelay = !config.hasGateway)
    }

    private fun openConnection(
        config: ConnectionConfig,
        generation: Long,
        preferRelay: Boolean = false,
    ) {
        if (!isCurrent(config, generation)) return
        val shouldUseRelay = config.hasRelay && (preferRelay || !config.hasGateway || !isLocalNetworkAvailable())
        if (shouldUseRelay) {
            openRelayConnection(config, generation)
        } else if (config.hasGateway) {
            openSocket(config, generation)
        } else {
            scheduleReconnect(config, generation, "No gateway or Relay configured.", fromRelay = preferRelay)
        }
    }

    private fun openSocket(config: ConnectionConfig, generation: Long) {
        if (!isCurrent(config, generation)) return
        synchronized(lock) {
            relayConnection?.close()
            relayConnection = null
            activeTransport = "lan"
        }
        setConnectionState("connecting")
        try {
            val request = Request.Builder()
                .url(realtimeUrl(config.gateway))
                .header("Sec-WebSocket-Protocol", REALTIME_SUBPROTOCOL)
                .build()
            socket = client.newWebSocket(request, socketListener(config, generation))
        } catch (error: Exception) {
            scheduleReconnect(config, generation, error.message, fromRelay = false)
        }
    }

    private fun openRelayConnection(config: ConnectionConfig, generation: Long) {
        if (!isCurrent(config, generation)) return
        if (!config.hasRelay) {
            scheduleReconnect(config, generation, "Relay is not configured.", fromRelay = true)
            return
        }
        val (storedWithSeed, seed) = LumeRelayProtocol.ensureSeed(config.toStored())
        synchronized(lock) {
            socket?.cancel()
            socket = null
            relayConnection?.close()
            relayConnection = null
            activeTransport = "relay"
        }
        setConnectionState("connecting")
        val conn = LumeRelayConnection(
            client = relayClient,
            credentials = storedWithSeed,
            seed = seed,
            scheduler = scheduler,
            listener = object : LumeRelayListener {
                override fun onAuthenticated() {
                    if (!isCurrent(config, generation)) return
                    synchronized(lock) {
                        reconnectAttempt = 0
                        reconnectFuture?.cancel(false)
                        reconnectFuture = null
                        discoveryInProgress = false
                        activeTransport = "relay"
                    }
                    setConnectionState("connected")
                }

                override fun onSnapshot(snapshot: JSONObject, sequence: Long) {
                    if (!isCurrent(config, generation)) return
                    latestSnapshot = snapshot
                    notifier.observe(snapshot)
                    syncForegroundLiveNotification()
                    persistSnapshot(config.deviceId, snapshot)
                    emit(
                        "sessionSnapshot",
                        JSONObject()
                            .put("sequence", sequence)
                            .put("cached", false)
                            .put("snapshot", snapshot),
                    )
                }

                override fun onUpdate(snapshot: JSONObject, events: org.json.JSONArray?) {
                    if (!isCurrent(config, generation)) return
                    latestSnapshot = snapshot
                    notifier.observeEvents(events)
                    notifier.observe(snapshot)
                    syncForegroundLiveNotification()
                    persistSnapshot(config.deviceId, snapshot)
                    emit(
                        "sessionDelta",
                        JSONObject()
                            .put("events", events)
                            .put("cached", false)
                            .put("snapshot", snapshot),
                    )
                }

                override fun onStreamError(
                    code: String,
                    message: String,
                    unauthorized: Boolean,
                    fromRelay: Boolean,
                ) {
                    if (!isCurrent(config, generation)) return
                    if (unauthorized && !fromRelay && code == "unauthorized") {
                        markDeviceRevoked(config, generation)
                    } else {
                        emit(
                            "streamError",
                            JSONObject()
                                .put("code", code)
                                .put("message", message)
                                .put("retryable", true),
                        )
                    }
                }

                override fun onDisconnected(reason: String?) {
                    if (!isCurrent(config, generation)) return
                    synchronized(lock) {
                        if (relayConnection != null && !relayConnection!!.isAuthenticated) {
                            relayConnection = null
                        }
                    }
                    scheduleReconnect(config, generation, reason, fromRelay = true)
                }

                override fun onNodePresence(online: Boolean) {
                    if (!isCurrent(config, generation)) return
                    if (!online) {
                        emitConnectionState("Desktop offline on Relay.")
                    }
                }
            },
        )
        synchronized(lock) {
            if (!isCurrentLocked(config, generation)) {
                conn.close()
                return
            }
            relayConnection = conn
        }
        try {
            conn.connect()
        } catch (error: Exception) {
            conn.close()
            scheduleReconnect(config, generation, error.message, fromRelay = true)
        }
    }

    private fun syncRelayKeyOverLan(config: ConnectionConfig, generation: Long) {
        synchronized(lock) {
            if (relaySyncDoneForGeneration == generation) return
            relaySyncDoneForGeneration = generation
        }
        storageScope.launch {
            val updated = runCatching {
                LumeRelayProtocol.registerKeyOverLan(client, config.toStored())
            }.getOrNull() ?: return@launch
            val updatedConfig = runCatching { updated.toConnectionConfig() }.getOrNull() ?: return@launch
            if (updatedConfig != config) {
                runCatching { credentialStore.save(updated) }
                synchronized(lock) {
                    if (isCurrentLocked(config, generation)) {
                        desiredConfig = updatedConfig
                    }
                }
            }
        }
    }

    private fun socketListener(
        config: ConnectionConfig,
        generation: Long,
    ) = object : WebSocketListener() {
        private val cachedTransportKey = transportKey(config.token)

        override fun onOpen(webSocket: WebSocket, response: Response) {
            if (!isCurrent(config, generation)) {
                webSocket.cancel()
                return
            }
            setConnectionState("authenticating")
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
            val encrypted = encrypt(
                cachedTransportKey,
                payload.toString(),
                "lume-stream-auth-v1",
            )
            val authentication = JSONObject()
                .put("deviceId", config.deviceId)
                .put("nonce", encrypted.nonce)
                .put("ciphertext", encrypted.ciphertext)
            if (!webSocket.send(authentication.toString())) {
                scheduleReconnect(config, generation, "Authentication could not be sent.")
            }
        }

        override fun onMessage(webSocket: WebSocket, text: String) {
            if (!isCurrent(config, generation)) return
            try {
                handleStreamMessage(config, generation, cachedTransportKey, text)
            } catch (error: Exception) {
                emit(
                    "streamError",
                    JSONObject()
                        .put("code", "invalid_stream_message")
                        .put("message", error.message ?: "The realtime message was invalid.")
                        .put("retryable", true),
                )
            }
        }

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
            if (code == 1008 && reason == "device_revoked") {
                markDeviceRevoked(config, generation)
            }
            webSocket.close(1000, null)
        }

        override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
            scheduleReconnect(config, generation, reason.ifBlank { null }, fromRelay = false)
        }

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
            scheduleReconnect(config, generation, t.message, fromRelay = false)
        }
    }

    private fun handleStreamMessage(
        config: ConnectionConfig,
        generation: Long,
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
        val decoded = decrypt(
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
                }
                setConnectionState("connected")
                syncRelayKeyOverLan(config, generation)
            }

            "snapshot" -> {
                val snapshot = message.getJSONObject("snapshot")
                latestSnapshot = snapshot
                notifier.observe(snapshot)
                syncForegroundLiveNotification()
                persistSnapshot(config.deviceId, snapshot)
                emit(
                    "sessionSnapshot",
                    JSONObject()
                        .put("sequence", message.optLong("sequence"))
                        .put("cached", false)
                        .put("snapshot", snapshot),
                )
            }

            "update" -> {
                val snapshot = message.getJSONObject("snapshot")
                latestSnapshot = snapshot
                notifier.observeEvents(message.optJSONArray("events"))
                notifier.observe(snapshot)
                syncForegroundLiveNotification()
                persistSnapshot(config.deviceId, snapshot)
                emit(
                    "sessionDelta",
                    JSONObject()
                        .put("events", message.optJSONArray("events"))
                        .put("cached", false)
                        .put("snapshot", snapshot),
                )
            }

            "error" -> emit("streamError", message)
        }
    }

    private fun scheduleReconnect(
        config: ConnectionConfig,
        generation: Long,
        reason: String?,
        fromRelay: Boolean = false,
    ) {
        val delay: Long
        val attempt: Int
        val shouldDiscover: Boolean
        val immediateRelayFallback: Boolean
        synchronized(lock) {
            if (!isCurrentLocked(config, generation)) return
            if (reconnectFuture?.isDone == false) return
            socket = null
            if (fromRelay) {
                relayConnection = null
            }
            reconnectAttempt += 1
            attempt = reconnectAttempt
            connectionState = "reconnecting"
            val currentConfig = desiredConfig ?: config
            val localNetwork = isLocalNetworkAvailable()
            immediateRelayFallback = !fromRelay && currentConfig.hasRelay && attempt == 1
            val now = System.currentTimeMillis()
            shouldDiscover = !immediateRelayFallback &&
                localNetwork &&
                attempt >= 2 &&
                currentConfig.desktopId != null &&
                !discoveryInProgress &&
                now - lastDiscoveryAt >= DISCOVERY_INTERVAL_MS
            if (immediateRelayFallback) {
                reconnectFuture = null
                delay = 0
            } else if (shouldDiscover) {
                discoveryInProgress = true
                lastDiscoveryAt = now
                reconnectFuture = null
                delay = 0
            } else {
                val multiplier = 1L shl min(attempt - 1, 5)
                delay = min(15_000L, 500L * multiplier)
                val useRelayNext = currentConfig.hasRelay &&
                    (!currentConfig.hasGateway || !localNetwork || !fromRelay)
                reconnectFuture = scheduler.schedule(
                    { openConnection(currentConfig, generation, preferRelay = useRelayNext) },
                    delay,
                    TimeUnit.MILLISECONDS,
                )
            }
        }
        if (immediateRelayFallback) {
            emitConnectionState("Connecting via Relay…", attempt, null)
            openConnection(desiredConfig ?: config, generation, preferRelay = true)
            return
        }
        emitConnectionState(
            if (shouldDiscover) "Looking for this Lume desktop on the local network." else reason,
            attempt,
            delay.takeUnless { shouldDiscover },
        )
        if (shouldDiscover) discoverGateway(desiredConfig ?: config, generation)
    }

    private fun discoverGateway(config: ConnectionConfig, generation: Long) {
        storageScope.launch {
            val discoveredGateway = runCatching {
                discovery.findGateway(config.desktopId!!)
            }.getOrNull()
            val candidate = discoveredGateway
                ?.takeIf { it != config.gateway }
                ?.let { config.copy(gateway = it) }
            val authenticated = candidate != null &&
                runCatching { probeGateway(candidate) }.getOrDefault(false)
            if (authenticated) {
                val verifiedCandidate = checkNotNull(candidate)
                val nextGeneration: Long
                synchronized(lock) {
                    if (!isCurrentLocked(config, generation)) {
                        discoveryInProgress = false
                        return@launch
                    }
                    connectionGeneration += 1
                    nextGeneration = connectionGeneration
                    desiredConfig = verifiedCandidate
                    reconnectAttempt = 0
                    reconnectFuture?.cancel(false)
                    reconnectFuture = null
                    discoveryInProgress = false
                    streamNonce = null
                    receivedSequence = 0
                    connectionState = "connecting"
                }
                runCatching { credentialStore.save(verifiedCandidate.toStored()) }
                emitConnectionState("Lume desktop found on the local network.")
                openSocket(verifiedCandidate, nextGeneration)
                return@launch
            }

            synchronized(lock) {
                if (!isCurrentLocked(config, generation)) {
                    discoveryInProgress = false
                    return@launch
                }
                discoveryInProgress = false
            }
            scheduleReconnect(
                config,
                generation,
                "The paired Lume desktop was not found on the local network.",
            )
        }
    }

    private fun probeGateway(config: ConnectionConfig): Boolean {
        return LumeGatewayProbe.authenticate(client, config.toStored(), config.gateway)
    }

    private fun disconnectInternal(stopBackgroundService: Boolean = true) {
        synchronized(lock) {
            connectionGeneration += 1
            desiredConfig = null
            reconnectFuture?.cancel(false)
            reconnectFuture = null
            socket?.close(1000, "Lume Mobile disconnected")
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
        if (stopBackgroundService) {
            LumeRealtimeService.stop(context)
            lastLiveNotificationFingerprint = ""
            LumeRealtimeService.cancelLiveNotification(context)
        }
        emitConnectionState()
    }

    private fun markDeviceRevoked(
        config: ConnectionConfig? = desiredConfig,
        generation: Long = connectionGeneration,
    ) {
        if (config != null && !isCurrent(config, generation)) return
        val active = config ?: desiredConfig
        disconnectInternal()
        if (active != null) {
            storageScope.launch {
                runCatching { credentialStore.markRevoked(active.deviceId) }
                runCatching { snapshotCache.clear() }
                runCatching { notifier.clear() }
            }
        }
        emit(
            "streamError",
            JSONObject()
                .put("code", "authentication_failed")
                .put("profileId", active?.id ?: JSONObject.NULL)
                .put("deviceId", active?.deviceId ?: JSONObject.NULL)
                .put("message", "This device was revoked on your computer. Scan a new QR code to pair again.")
                .put("retryable", false),
        )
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

    private fun setConnectionState(value: String) {
        synchronized(lock) {
            connectionState = value
        }
        emitConnectionState()
        if (appInForeground) syncForegroundLiveNotification()
    }

    private suspend fun restoreCachedSnapshot(config: ConnectionConfig) {
        val cached = snapshotCache.read(config.deviceId) ?: return
        val snapshot = runCatching { JSONObject(cached.json) }.getOrNull() ?: return
        latestSnapshot = snapshot
        emit(
            "sessionSnapshot",
            JSONObject()
                .put("sequence", 0)
                .put("cached", true)
                .put("cachedAt", cached.updatedAt)
                .put("snapshot", snapshot),
        )
    }

    private fun persistSnapshot(deviceId: String, snapshot: JSONObject) {
        val serialized = snapshot.toString()
        storageScope.launch {
            runCatching { snapshotCache.save(deviceId, serialized) }
        }
    }

    private fun statusPayload(): JSObject {
        val result = JSObject()
        result.put("available", true)
        result.put("status", connectionState)
        result.put("transport", activeTransport)
        result.put("reconnectAttempt", reconnectAttempt)
        result.put(
            "notificationsEnabled",
            LumeNativePreferences.notificationsEnabled(context),
        )
        result.put(
            "backgroundEnabled",
            LumeNativePreferences.backgroundEnabled(context),
        )
        return result
    }

    private fun emitConnectionState(
        reason: String? = null,
        attempt: Int = reconnectAttempt,
        retryInMs: Long? = null,
    ) {
        val payload = JSONObject()
            .put("available", true)
            .put("status", connectionState)
            .put("transport", activeTransport)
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

    private fun isCurrent(config: ConnectionConfig, generation: Long): Boolean =
        synchronized(lock) { isCurrentLocked(config, generation) }

    private fun isCurrentLocked(config: ConnectionConfig, generation: Long): Boolean {
        val current = desiredConfig ?: return false
        return connectionGeneration == generation &&
            current.deviceId == config.deviceId &&
            current.gateway == config.gateway
    }

    private fun validateConfig(config: ConnectionConfig) {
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
            if (
                !LumeRelayProtocol.isAllowedRelayUrl(config.relayUrl) ||
                config.relayRoom!!.length !in 8..128
            ) {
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
        if (address.isLoopbackAddress || address.isSiteLocalAddress || address.isLinkLocalAddress) {
            return true
        }
        val bytes = address.address
        return bytes.size == 16 && (bytes[0].toInt() and 0xfe) == 0xfc
    }

    private fun ConnectionConfig.toStored() = LumeStoredCredentials(
        gateway = gateway,
        desktopId = desktopId,
        deviceId = deviceId,
        token = token,
        relayUrl = relayUrl,
        relayRoom = relayRoom,
        relaySeed = relaySeed,
        id = id,
        name = name,
        deviceName = deviceName,
        lastConnectedAt = lastConnectedAt,
    )

    private fun LumeStoredCredentials.toConnectionConfig() = ConnectionConfig(
        id = id,
        name = name,
        deviceName = deviceName,
        gateway = gateway,
        desktopId = desktopId,
        deviceId = deviceId,
        token = token,
        relayUrl = relayUrl,
        relayRoom = relayRoom,
        relaySeed = relaySeed,
        lastConnectedAt = lastConnectedAt,
    ).also(::validateConfig)

    private fun isAllowedApiPath(path: String): Boolean {
        if (!path.startsWith("/api/v1/")) return false
        return path.substringBefore('?') !in setOf(
            "/api/v1/pair",
            "/api/v1/pair-secure",
            "/api/v1/secure",
            REALTIME_PATH,
        )
    }

    private fun realtimeUrl(gateway: String): String {
        val uri = URI(gateway)
        val scheme = when (uri.scheme.lowercase()) {
            "http" -> "ws"
            "https" -> "wss"
            else -> throw IllegalArgumentException("Unsupported gateway scheme.")
        }
        return URI(scheme, uri.userInfo, uri.host, uri.port, REALTIME_PATH, null, null).toString()
    }

    private fun transportKey(token: String): ByteArray =
        LumeTransportCrypto.keyFromToken(token)

    private fun encrypt(key: ByteArray, cleartext: String, aad: String): LumeEncryptedEnvelope =
        LumeTransportCrypto.encrypt(key, cleartext, aad)

    private fun decrypt(key: ByteArray, envelope: LumeEncryptedEnvelope, aad: String): String =
        LumeTransportCrypto.decrypt(key, envelope, aad)

    private fun randomValue(bytes: Int): String {
        val value = ByteArray(bytes)
        random.nextBytes(value)
        return LumeTransportCrypto.encode(value)
    }

    private companion object {
        const val REALTIME_PATH = "/api/v1/ws"
        const val REALTIME_SUBPROTOCOL = "lume.hub.v1"
        const val DISCOVERY_INTERVAL_MS = 15_000L
        val PERMANENT_AUTH_ERROR_CODES = setOf("invalid_device", "invalid_token")
        val JSON_MEDIA_TYPE = "application/json; charset=utf-8".toMediaType()
    }
}
