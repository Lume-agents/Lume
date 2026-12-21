package com.tulerws.lume.mobile

import android.content.Context
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import kotlinx.coroutines.flow.first
import org.json.JSONArray
import org.json.JSONObject
import java.util.Base64

internal data class LumeStoredCredentials(
    val gateway: String,
    val desktopId: String?,
    val deviceId: String,
    val token: String,
    val relayUrl: String? = null,
    val relayRoom: String? = null,
    val relaySeed: String? = null,
    val id: String = computeProfileId(desktopId, relayRoom, gateway, deviceId),
    val name: String? = null,
    val deviceName: String? = null,
    val lastConnectedAt: Long = 0L,
    val revoked: Boolean = false,
) {
    val hasGateway: Boolean
        get() = gateway.startsWith("http")

    val hasRelay: Boolean
        get() = !relayUrl.isNullOrBlank() && !relayRoom.isNullOrBlank()

    companion object {
        fun computeProfileId(
            desktopId: String?,
            relayRoom: String?,
            gateway: String,
            deviceId: String,
        ): String {
            if (!desktopId.isNullOrBlank()) return "desktop:${desktopId.trim()}"
            if (!relayRoom.isNullOrBlank()) return "room:${relayRoom.trim()}"
            val cleanGateway = gateway.trim().trimEnd('/')
            if (cleanGateway.startsWith("http")) return "gw:$cleanGateway"
            return "dev:${deviceId.trim()}"
        }
    }
}

internal data class LumeSavedStore(
    val activeId: String? = null,
    val autoConnect: Boolean = true,
    val monitoredIds: List<String> = emptyList(),
    val profiles: List<LumeStoredCredentials> = emptyList(),
) {
    fun activeProfile(): LumeStoredCredentials? {
        val current = activeId?.let { id -> profiles.firstOrNull { it.id == id } }
        if (current != null && !current.revoked) return current
        return null
    }

    fun monitoredProfiles(): List<LumeStoredCredentials> {
        val active = activeProfile()
        val byId = profiles.filterNot { it.revoked }.associateBy { it.id }
        val result = LinkedHashMap<String, LumeStoredCredentials>()
        if (active != null) result[active.id] = active
        for (id in monitoredIds) {
            val profile = byId[id] ?: continue
            result[profile.id] = profile
        }
        return result.values.take(MAX_MONITORED_PROFILES)
    }

    companion object {
        const val MAX_MONITORED_PROFILES = 6
    }
}

private val Context.lumeCredentialDataStore by preferencesDataStore(
    name = "lume_native_credentials",
)

internal class LumeCredentialStore(
    private val context: Context,
) {
    private val cipher = LumeKeystoreCipher("lume.native.credentials.v1")

    suspend fun readStore(): LumeSavedStore {
        val prefs = context.lumeCredentialDataStore.data.first()
        val encodedV2 = prefs[SAVED_PROFILES_KEY]
        if (encodedV2 != null) {
            decodeStore(encodedV2)?.let { return it }
        }
        val legacyEncoded = prefs[CREDENTIALS_KEY] ?: return LumeSavedStore()
        val legacy = decodeSingle(legacyEncoded) ?: return LumeSavedStore()
        val migrated = LumeSavedStore(
            activeId = legacy.id,
            autoConnect = true,
            monitoredIds = listOf(legacy.id),
            profiles = listOf(legacy),
        )
        runCatching { writeStore(migrated) }
        return migrated
    }

    suspend fun read(): LumeStoredCredentials? {
        val store = readStore()
        return store.activeProfile()
    }

    suspend fun findById(id: String): LumeStoredCredentials? =
        readStore().profiles.firstOrNull { it.id == id }

    suspend fun save(credentials: LumeStoredCredentials): LumeStoredCredentials =
        upsert(credentials, setActive = true)

    suspend fun upsert(
        credentials: LumeStoredCredentials,
        setActive: Boolean = true,
    ): LumeStoredCredentials {
        val store = readStore()
        val matching = store.profiles.firstOrNull { existing ->
            existing.id == credentials.id ||
                (!credentials.desktopId.isNullOrBlank() && existing.desktopId == credentials.desktopId) ||
                (!credentials.relayRoom.isNullOrBlank() && existing.relayRoom == credentials.relayRoom) ||
                existing.deviceId == credentials.deviceId
        }
        val now = System.currentTimeMillis()
        val resolvedId = matching?.id ?: credentials.id
        val merged = credentials.copy(
            id = resolvedId,
            name = credentials.name?.trim()?.takeIf(String::isNotBlank) ?: matching?.name,
            deviceName = credentials.deviceName?.trim()?.takeIf(String::isNotBlank) ?: matching?.deviceName,
            gateway = credentials.gateway.takeIf { it.startsWith("http") } ?: matching?.gateway.orEmpty(),
            desktopId = credentials.desktopId ?: matching?.desktopId,
            relayUrl = credentials.relayUrl ?: matching?.relayUrl,
            relayRoom = credentials.relayRoom ?: matching?.relayRoom,
            relaySeed = credentials.relaySeed ?: matching?.relaySeed,
            lastConnectedAt = if (credentials.lastConnectedAt > 0L) credentials.lastConnectedAt else now,
            revoked = false,
        )
        val updatedList = buildList {
            add(merged)
            for (item in store.profiles) {
                if (item.id != resolvedId) add(item)
            }
        }.take(MAX_PROFILES)
        val nextMonitored = buildList {
            if (setActive) add(merged.id)
            for (existingId in store.monitoredIds) {
                val mapped = if (existingId == matching?.id) merged.id else existingId
                if (mapped !in this && updatedList.any { it.id == mapped && !it.revoked }) add(mapped)
            }
            if (!setActive && merged.id !in this && store.monitoredIds.isEmpty()) add(merged.id)
        }.take(LumeSavedStore.MAX_MONITORED_PROFILES)
        val nextStore = store.copy(
            activeId = if (setActive) merged.id else store.activeId,
            monitoredIds = nextMonitored,
            profiles = updatedList,
        )
        writeStore(nextStore)
        return merged
    }

    suspend fun selectActive(id: String?): LumeStoredCredentials? {
        val store = readStore()
        if (id == null) {
            writeStore(store.copy(activeId = null))
            return null
        }
        val target = store.profiles.firstOrNull { it.id == id } ?: return null
        val updatedTarget = target.copy(lastConnectedAt = System.currentTimeMillis())
        val reordered = buildList {
            add(updatedTarget)
            for (item in store.profiles) {
                if (item.id != id) add(item)
            }
        }
        val nextMonitored = buildList {
            add(updatedTarget.id)
            for (existingId in store.monitoredIds) {
                if (existingId != updatedTarget.id && reordered.any { it.id == existingId && !it.revoked }) {
                    add(existingId)
                }
            }
        }.take(LumeSavedStore.MAX_MONITORED_PROFILES)
        writeStore(store.copy(activeId = updatedTarget.id, monitoredIds = nextMonitored, profiles = reordered))
        return updatedTarget
    }

    suspend fun setMonitoredIds(ids: List<String>, activeOverride: String? = null): LumeSavedStore {
        val store = readStore()
        val validIds = store.profiles.filterNot { it.revoked }.map { it.id }.toSet()
        val filtered = ids.map(String::trim).filter { it in validIds }.distinct()
            .take(LumeSavedStore.MAX_MONITORED_PROFILES)
        val nextActive = when {
            activeOverride != null && activeOverride in filtered -> activeOverride
            store.activeId != null && store.activeId in filtered -> store.activeId
            else -> filtered.firstOrNull()
        }
        val next = store.copy(activeId = nextActive, monitoredIds = filtered)
        writeStore(next)
        return next
    }

    suspend fun setMonitored(id: String, enabled: Boolean): LumeSavedStore {
        val store = readStore()
        val current = store.monitoredProfiles().map { it.id }
        val nextIds = if (enabled) {
            (current + id).distinct()
        } else {
            current.filterNot { it == id }
        }
        return setMonitoredIds(nextIds)
    }

    suspend fun setAutoConnect(enabled: Boolean) {
        val store = readStore()
        writeStore(store.copy(autoConnect = enabled))
    }

    suspend fun rename(id: String, name: String): Boolean {
        val clean = name.trim().take(64)
        if (clean.isEmpty()) return false
        val store = readStore()
        var found = false
        val updated = store.profiles.map { item ->
            if (item.id == id) {
                found = true
                item.copy(name = clean)
            } else {
                item
            }
        }
        if (found) writeStore(store.copy(profiles = updated))
        return found
    }

    suspend fun updateMetadata(
        deviceId: String,
        desktopName: String?,
        desktopId: String?,
        deviceName: String?,
    ): Boolean {
        val store = readStore()
        var changed = false
        val updated = store.profiles.map { item ->
            if (item.deviceId != deviceId) {
                item
            } else {
                val nextName = if (item.name.isNullOrBlank()) {
                    desktopName?.trim()?.takeIf(String::isNotBlank)
                } else {
                    item.name
                }
                val nextDesktopId = desktopId?.trim()?.takeIf(String::isNotBlank) ?: item.desktopId
                val nextDeviceName = deviceName?.trim()?.takeIf(String::isNotBlank) ?: item.deviceName
                val candidate = item.copy(
                    name = nextName,
                    desktopId = nextDesktopId,
                    deviceName = nextDeviceName,
                    lastConnectedAt = System.currentTimeMillis(),
                    revoked = false,
                )
                if (candidate != item) changed = true
                candidate
            }
        }
        if (changed) writeStore(store.copy(profiles = updated))
        return changed
    }

    suspend fun markRevoked(deviceId: String): Boolean {
        val store = readStore()
        var affectedId: String? = null
        val updated = store.profiles.map { item ->
            if (item.deviceId == deviceId) {
                affectedId = item.id
                item.copy(revoked = true)
            } else {
                item
            }
        }
        if (affectedId == null) return false
        val nextMonitored = store.monitoredIds.filterNot { it == affectedId }
        val nextActive = if (store.activeId == affectedId) nextMonitored.firstOrNull() else store.activeId
        writeStore(store.copy(activeId = nextActive, monitoredIds = nextMonitored, profiles = updated))
        return true
    }

    suspend fun remove(id: String): String? {
        val store = readStore()
        val removed = store.profiles.firstOrNull { it.id == id } ?: return null
        val remaining = store.profiles.filterNot { it.id == id }
        val nextMonitored = store.monitoredIds.filterNot { it == id }
        val nextActive = if (store.activeId == id) nextMonitored.firstOrNull() else store.activeId
        writeStore(store.copy(activeId = nextActive, monitoredIds = nextMonitored, profiles = remaining))
        return removed.deviceId
    }

    suspend fun clear() {
        context.lumeCredentialDataStore.edit { preferences ->
            preferences.remove(CREDENTIALS_KEY)
            preferences.remove(SAVED_PROFILES_KEY)
        }
        cipher.clear()
    }

    private suspend fun writeStore(store: LumeSavedStore) {
        val root = JSONObject()
            .put("activeId", store.activeId ?: JSONObject.NULL)
            .put("autoConnect", store.autoConnect)
            .put("monitoredIds", JSONArray(store.monitoredIds))
            .put(
                "profiles",
                JSONArray().apply {
                    for (item in store.profiles) put(encodeProfile(item))
                },
            )
        val encoded = Base64.getEncoder().encodeToString(
            cipher.encrypt(root.toString().toByteArray(Charsets.UTF_8)),
        )
        val active = store.activeProfile()
        val legacyEncoded = active?.let {
            Base64.getEncoder().encodeToString(
                cipher.encrypt(encodeProfile(it).toString().toByteArray(Charsets.UTF_8)),
            )
        }
        context.lumeCredentialDataStore.edit { preferences ->
            preferences[SAVED_PROFILES_KEY] = encoded
            if (legacyEncoded != null) {
                preferences[CREDENTIALS_KEY] = legacyEncoded
            } else {
                preferences.remove(CREDENTIALS_KEY)
            }
        }
    }

    private fun decodeStore(encoded: String): LumeSavedStore? {
        val encrypted = runCatching { Base64.getDecoder().decode(encoded) }.getOrNull() ?: return null
        val cleartext = cipher.decrypt(encrypted)?.toString(Charsets.UTF_8) ?: return null
        return runCatching {
            val root = JSONObject(cleartext)
            val activeId = if (root.isNull("activeId")) {
                null
            } else {
                root.optString("activeId").takeIf(String::isNotBlank)
            }
            val autoConnect = root.optBoolean("autoConnect", true)
            val monitoredArray = root.optJSONArray("monitoredIds")
            val monitoredIds = buildList {
                if (monitoredArray != null) {
                    for (index in 0 until monitoredArray.length()) {
                        monitoredArray.optString(index).trim().takeIf(String::isNotBlank)?.let(::add)
                    }
                } else if (activeId != null) {
                    add(activeId)
                }
            }.distinct()
            val array = root.optJSONArray("profiles") ?: JSONArray()
            val profiles = ArrayList<LumeStoredCredentials>(array.length())
            for (index in 0 until array.length()) {
                val obj = array.optJSONObject(index) ?: continue
                parseProfile(obj)?.let(profiles::add)
            }
            LumeSavedStore(
                activeId = activeId,
                autoConnect = autoConnect,
                monitoredIds = monitoredIds,
                profiles = profiles,
            )
        }.getOrNull()
    }

    private fun decodeSingle(encoded: String): LumeStoredCredentials? {
        val encrypted = runCatching { Base64.getDecoder().decode(encoded) }.getOrNull() ?: return null
        val cleartext = cipher.decrypt(encrypted)?.toString(Charsets.UTF_8) ?: return null
        return runCatching { parseProfile(JSONObject(cleartext)) }.getOrNull()
    }

    private fun encodeProfile(credentials: LumeStoredCredentials): JSONObject = JSONObject()
        .put("id", credentials.id)
        .put("name", credentials.name ?: JSONObject.NULL)
        .put("deviceName", credentials.deviceName ?: JSONObject.NULL)
        .put("gateway", credentials.gateway)
        .put("desktopId", credentials.desktopId ?: JSONObject.NULL)
        .put("deviceId", credentials.deviceId)
        .put("token", credentials.token)
        .put("relayUrl", credentials.relayUrl ?: JSONObject.NULL)
        .put("relayRoom", credentials.relayRoom ?: JSONObject.NULL)
        .put("relaySeed", credentials.relaySeed ?: JSONObject.NULL)
        .put("lastConnectedAt", credentials.lastConnectedAt)
        .put("revoked", credentials.revoked)

    private fun parseProfile(value: JSONObject): LumeStoredCredentials? {
        val gateway = value.optString("gateway", "")
        val desktopId = value.optNullableString("desktopId")
        val deviceId = value.optString("deviceId", "")
        val token = value.optString("token", "")
        val relayUrl = value.optNullableString("relayUrl")
        val relayRoom = value.optNullableString("relayRoom")
        val relaySeed = value.optNullableString("relaySeed")
        val id = value.optNullableString("id")
            ?: LumeStoredCredentials.computeProfileId(desktopId, relayRoom, gateway, deviceId)
        return LumeStoredCredentials(
            gateway = gateway,
            desktopId = desktopId,
            deviceId = deviceId,
            token = token,
            relayUrl = relayUrl,
            relayRoom = relayRoom,
            relaySeed = relaySeed,
            id = id,
            name = value.optNullableString("name"),
            deviceName = value.optNullableString("deviceName"),
            lastConnectedAt = value.optLong("lastConnectedAt", 0L),
            revoked = value.optBoolean("revoked", false),
        ).takeIf {
            (it.hasGateway || it.hasRelay) &&
                it.deviceId.isNotBlank() &&
                it.token.isNotBlank()
        }
    }

    private fun JSONObject.optNullableString(key: String): String? =
        if (isNull(key)) null else optString(key).takeIf(String::isNotBlank)

    private companion object {
        const val MAX_PROFILES = 12
        val CREDENTIALS_KEY = stringPreferencesKey("paired_device")
        val SAVED_PROFILES_KEY = stringPreferencesKey("saved_connections_v2")
    }
}
