package com.tulerws.lume.mobile

import java.io.File
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

/** The same cases the computer produces the updates for (tests/fixtures/mobile-patches.json). */
class LumeSnapshotPatchTest {
    private val cases: List<JSONObject> = run {
        val fixture = generateSequence(File("").absoluteFile) { it.parentFile }
            .map { File(it, "tests/fixtures/mobile-patches.json") }
            .first(File::isFile)
        val list = JSONObject(fixture.readText()).getJSONArray("cases")
        (0 until list.length()).map(list::getJSONObject)
    }

    @Test
    fun appliesEveryUpdateWithoutChangingTheEarlierSnapshot() {
        for (case in cases) {
            val name = case.getString("name")
            val base = case.getJSONObject("base")
            val before = base.toString()
            val result = LumeSnapshotPatch.apply(base, case.getJSONObject("patch"))
            assertNotNull(name, result)
            assertEquals(name, plain(case.getJSONObject("next")), plain(result))
            assertEquals(name, before, base.toString())
        }
    }

    @Test
    fun sharesWhatDidNotChange() {
        val base = cases[0].getJSONObject("base")
        val result = LumeSnapshotPatch.apply(base, cases[0].getJSONObject("patch"))!!
        assertSame(base.getJSONArray("sessions").get(1), result.getJSONArray("sessions").get(1))
    }

    @Test
    fun asksForTheWholeSnapshotWhenSomethingIsMissing() {
        val base = cases[0].getJSONObject("base")
        val first = base.getJSONArray("sessions").getJSONObject(0)
        val patch = cases[0].getJSONObject("patch")
        assertNull(LumeSnapshotPatch.apply(JSONObject().put("sessions", JSONArray().put(first)), patch))
        assertNull(LumeSnapshotPatch.apply(JSONObject(), patch))
    }

    /** JSON objects compare by identity; maps and lists compare by content. */
    private fun plain(value: Any?): Any? = when (value) {
        is JSONObject -> value.keys().asSequence().associateWith { plain(value.get(it)) }
        is JSONArray -> (0 until value.length()).map { plain(value.get(it)) }
        else -> value
    }
}
