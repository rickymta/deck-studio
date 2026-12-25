package io.github.rickymta.deckstudio.plugins

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PluginDataTest {
    private fun isStart(json: String) = PluginData.isStart(Json.parseToJsonElement(json))

    @Test fun startOnTheDeckConnection() {
        assertTrue(isStart("""{"type":"start"}"""))
        assertFalse(isStart("""{"type":"other"}"""))
        assertFalse(isStart("\"start\""))
    }

    @Test fun jsonGoesThereAndBack() {
        val m = PluginData.message(buildJsonObject { put("type", "é") })
        assertEquals(listOf<Byte>(1, 0), m.take(2))
        assertEquals("é", PluginData.json(m)?.type)
    }

    @Test fun anythingElseIsNoJson() {
        assertNull(PluginData.json(byteArrayOf(1)))
        assertNull(PluginData.json(byteArrayOf(1, 9, 1)))
        assertNull(PluginData.json(byteArrayOf(1, 0) + "[]".toByteArray()))
        assertNull(PluginData.json(byteArrayOf(1, 0) + "{".toByteArray()))
        assertNull(PluginData.json(byteArrayOf(1, 0) + """{"type":{}}""".toByteArray())?.type)
    }
}
