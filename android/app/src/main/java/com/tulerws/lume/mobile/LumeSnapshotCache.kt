package com.tulerws.lume.mobile

import android.content.Context
import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.Room
import androidx.room.RoomDatabase
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONObject

@Entity(tableName = "lume_snapshot_cache")
internal data class LumeCachedSnapshot(
    @PrimaryKey
    val deviceId: String,
    val encryptedSnapshot: ByteArray,
    val updatedAt: Long,
)

@Dao
internal interface LumeSnapshotDao {
    @Query("SELECT * FROM lume_snapshot_cache WHERE deviceId = :deviceId LIMIT 1")
    suspend fun find(deviceId: String): LumeCachedSnapshot?

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun save(snapshot: LumeCachedSnapshot)

    @Query("DELETE FROM lume_snapshot_cache WHERE deviceId = :deviceId")
    suspend fun removeDevice(deviceId: String)

    @Query("DELETE FROM lume_snapshot_cache")
    suspend fun clear()
}

@Database(
    entities = [LumeCachedSnapshot::class],
    version = 1,
    exportSchema = false,
)
internal abstract class LumeCacheDatabase : RoomDatabase() {
    abstract fun snapshots(): LumeSnapshotDao
}

internal data class LumeRestoredSnapshot(
    val json: String,
    val updatedAt: Long,
)

/**
 * Saves the latest snapshot of each computer every few seconds at most: a save encrypts and writes every conversation,
 * and an agent at work changes them several times a second.
 */
internal class LumeSnapshotSaver(
    private val scope: CoroutineScope,
    private val cache: LumeSnapshotCache,
) {
    private val waiting = HashMap<String, JSONObject>()

    fun offer(deviceId: String, snapshot: JSONObject) {
        val scheduled = synchronized(waiting) { waiting.put(deviceId, snapshot) != null }
        if (scheduled) return
        scope.launch {
            delay(SAVE_INTERVAL_MS)
            val latest = synchronized(waiting) { waiting.remove(deviceId) } ?: return@launch
            runCatching { cache.save(deviceId, latest.toString()) }
        }
    }

    /** Drops what is waiting for a computer that was removed, or for all of them. */
    fun forget(deviceId: String? = null) {
        synchronized(waiting) { if (deviceId == null) waiting.clear() else waiting.remove(deviceId) }
    }

    private companion object {
        const val SAVE_INTERVAL_MS = 3_000L
    }
}

internal class LumeSnapshotCache(context: Context) {
    private val database = Room.databaseBuilder(
        context.applicationContext,
        LumeCacheDatabase::class.java,
        "lume_native_cache.db",
    ).build()
    private val cipher = LumeKeystoreCipher("lume.native.snapshot-cache.v1")

    suspend fun read(deviceId: String): LumeRestoredSnapshot? {
        val cached = database.snapshots().find(deviceId) ?: return null
        val cleartext = cipher.decrypt(cached.encryptedSnapshot) ?: return null
        return LumeRestoredSnapshot(
            json = cleartext.toString(Charsets.UTF_8),
            updatedAt = cached.updatedAt,
        )
    }

    suspend fun save(deviceId: String, snapshot: String) {
        val cleartext = snapshot.toByteArray(Charsets.UTF_8)
        if (cleartext.size > MAX_SNAPSHOT_BYTES) return
        database.snapshots().save(
            LumeCachedSnapshot(
                deviceId = deviceId,
                encryptedSnapshot = cipher.encrypt(cleartext),
                updatedAt = System.currentTimeMillis(),
            ),
        )
    }

    suspend fun remove(deviceId: String) {
        database.snapshots().removeDevice(deviceId)
    }

    suspend fun clear() {
        database.snapshots().clear()
        cipher.clear()
    }

    fun close() {
        database.close()
    }

    private companion object {
        const val MAX_SNAPSHOT_BYTES = 5 * 1024 * 1024
    }
}
