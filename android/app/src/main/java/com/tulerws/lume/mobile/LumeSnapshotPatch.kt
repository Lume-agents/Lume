package com.tulerws.lume.mobile

import org.json.JSONArray
import org.json.JSONObject

/**
 * Updates of the stream that carry only what changed (`SnapshotPatch` in the computer's mobile_updates.rs).
 */
internal object LumeSnapshotPatch {
    /**
     * The snapshot after [patch]. [snapshot] is left as it is, because the notifications may be reading it; what did
     * not change is shared with it. Null when something is missing here and the whole snapshot must be asked for.
     */
    fun apply(snapshot: JSONObject, patch: JSONObject): JSONObject? {
        val sessions = byId(snapshot.optJSONArray("sessions"))
        for (change in objects(patch.optJSONArray("sessions"))) {
            val id = change.optString("id")
            val next = sessions[id]?.let(::copy) ?: JSONObject()
            change.optJSONObject("fields")?.let { putAll(next, it) }
            val removed = change.optJSONArray("removed")
            for (index in 0 until (removed?.length() ?: 0)) next.remove(removed!!.getString(index))
            val lists = change.optJSONObject("lists")
            for (name in lists?.keys()?.asSequence()?.toList().orEmpty()) {
                val list = patchList(next.optJSONArray(name), lists!!.getJSONObject(name)) ?: return null
                next.put(name, list)
            }
            sessions[id] = next
        }
        val ordered = JSONArray()
        val ids = patch.optJSONArray("sessionIds") ?: return null
        for (index in 0 until ids.length()) ordered.put(sessions[ids.getString(index)] ?: return null)
        val result = copy(snapshot)
        patch.optJSONObject("fields")?.let { putAll(result, it) }
        return result.put("sessions", ordered)
    }

    private fun patchList(current: JSONArray?, patch: JSONObject): JSONArray? {
        val items = byId(current)
        val before = items.keys.toList()
        for (item in objects(patch.optJSONArray("items"))) items[item.optString("id")] = item
        val ids = patch.optJSONArray("ids")
            ?.let { ids -> (0 until ids.length()).map(ids::getString) }
            ?: before
        val list = JSONArray()
        for (id in ids) list.put(items[id] ?: return null)
        return list
    }

    private fun objects(array: JSONArray?): List<JSONObject> =
        (0 until (array?.length() ?: 0)).mapNotNull { array!!.optJSONObject(it) }

    private fun byId(array: JSONArray?): LinkedHashMap<String, JSONObject> =
        objects(array).associateByTo(LinkedHashMap()) { it.optString("id") }

    private fun copy(source: JSONObject): JSONObject = JSONObject().also { putAll(it, source) }

    private fun putAll(target: JSONObject, source: JSONObject) {
        for (key in source.keys()) target.put(key, source.get(key))
    }
}

/** A snapshot and its revision, which grows with each change: a patch names the revision it builds on. */
internal data class LumeSnapshotState(val snapshot: JSONObject?, val revision: Long)
