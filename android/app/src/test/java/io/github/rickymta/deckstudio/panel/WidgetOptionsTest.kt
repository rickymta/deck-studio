package io.github.rickymta.deckstudio.panel

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Test

class WidgetOptionsTest {
    private fun json(s: String): JsonObject = Json.parseToJsonElement(s).jsonObject

    @Test fun flag_reads_a_boolean_or_the_default() {
        val o = json("""{"on":true,"off":false,"text":"true","none":null,"list":[]}""")
        assertEquals(true, o.flag("on", false))
        assertEquals(false, o.flag("off", true))
        for (key in listOf("missing", "text", "none", "list")) {
            assertEquals(key, true, o.flag(key, true))
            assertEquals(key, false, o.flag(key, false))
        }
    }

    @Test fun string_reads_a_string_or_nothing() {
        val o = json("""{"title":"Trip","number":5,"none":null,"object":{}}""")
        assertEquals("Trip", o.string("title"))
        for (key in listOf("missing", "number", "none", "object")) assertEquals(key, "", o.string(key))
    }

    @Test fun zones_keep_their_order_and_an_unnamed_one_shows_its_id() {
        val o = json("""{"zones":[{"label":"Home","tz":"Asia/Ho_Chi_Minh"},{"label":"","tz":"UTC"},7]}""")
        assertEquals(listOf(ZoneOption("Home", "Asia/Ho_Chi_Minh"), ZoneOption("UTC", "UTC")), o.zones())
        assertEquals(emptyList<ZoneOption>(), json("{}").zones())
        assertEquals(emptyList<ZoneOption>(), json("""{"zones":"UTC"}""").zones())
    }
}
