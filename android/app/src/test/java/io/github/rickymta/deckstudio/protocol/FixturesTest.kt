package io.github.rickymta.deckstudio.protocol

import java.io.File
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

class FixturesTest {
    @Test fun everyFixtureRoundTrips() {
        val dir = File(javaClass.classLoader!!.getResource("client.hello.json")!!.toURI()).parentFile!!
        val files = dir.listFiles { f -> f.name.endsWith(".json") }!!.sortedBy { it.name }
        assertTrue("crypto.vectors.json" in files.map { it.name })
        assertTrue("alerts.cases.json" in files.map { it.name })
        assertEquals(38, files.size)
        for (f in files) {
            if (f.name == "crypto.vectors.json" || f.name == "alerts.cases.json") continue // not messages; see SessionCryptoTest, AlertRulesTest
            val text = f.readText()
            val original = Json.parseToJsonElement(text)
            val again = when {
                f.name.startsWith("client.") -> Json.parseToJsonElement(Protocol.encode(Protocol.decodeClient(text)))
                f.name.startsWith("server.") -> Json.parseToJsonElement(Protocol.encodeServer(Protocol.decodeServer(text)!!))
                else -> { fail("${f.name}: must start with client. or server."); continue }
            }
            assertJsonEquals(f.name, original, again)
        }
    }

    private fun assertJsonEquals(path: String, a: JsonElement, b: JsonElement) {
        when {
            a is JsonObject && b is JsonObject -> {
                assertEquals("$path keys", a.keys, b.keys)
                for (k in a.keys) assertJsonEquals("$path.$k", a.getValue(k), b.getValue(k))
            }
            a is JsonArray && b is JsonArray -> {
                assertEquals("$path size", a.size, b.size)
                for (i in a.indices) assertJsonEquals("$path[$i]", a[i], b[i])
            }
            a is JsonPrimitive && b is JsonPrimitive && !a.isString && a.content.toDoubleOrNull() != null ->
                assertEquals(path, a.content.toDouble(), b.content.toDouble(), 1e-4)
            else -> assertEquals(path, a, b)
        }
    }

    private fun server(name: String) =
        Protocol.decodeServer(File(javaClass.classLoader!!.getResource(name)!!.toURI()).readText())

    @Test fun panelDecodesPagesAndRawOptions() {
        val m = server("server.panel.json") as Panel
        assertEquals(listOf("home", "deck"), m.pages.map { it.id })
        val clock = m.pages[0].widgets[0]
        assertEquals("clock", clock.type)
        assertEquals(JsonPrimitive(true), clock.options["seconds"])
        val metric = m.pages[0].widgets[1]
        assertEquals(listOf(6, 0, 3, 2), listOf(metric.x, metric.y, metric.w, metric.h))
    }

    @Test fun mediaNoneDecodes() {
        assertEquals(Media(none = true), server("server.mediaNone.json"))
    }

    @Test fun statsWithNullsParses() {
        val text = File(javaClass.classLoader!!.getResource("server.stats-nulls.json")!!.toURI()).readText()
        val m = Protocol.decodeServer(text) as Stats
        assertNull(m.gpu); assertNull(m.cpu.tempC); assertNull(m.cpu.clockMHz)
        assertTrue(m.disks.isEmpty())
    }

    @Test fun unknownAlertsFieldsIgnored() {
        val m = Protocol.decodeServer(
            """{"type":"alerts","todoReminders":false,"leadMinutes":60,"dayTime":"08:15","batteryAlerts":true,"batteryFirst":30,"batterySecond":5,"snooze":1}""",
        )
        assertEquals(Alerts(false, 60, "08:15", true, 30, 5), m)
    }

    @Test fun agendaWithoutDueTimeDecodes() {
        val m = Protocol.decodeServer(
            """{"type":"agenda","todos":[{"id":"a","title":"t","note":"","due":"2026-12-22","done":false,"order":0}]}""",
        ) as Agenda
        assertNull(m.todos[0].dueTime)
    }

    @Test fun weatherClearDecodes() {
        assertEquals(WeatherClear, Protocol.decodeServer("""{"type":"weatherClear"}"""))
    }

    @Test fun buttonModeDefaultsToTap() {
        val m = Protocol.decodeServer(
            """{"type":"layout","pageId":"p","rows":1,"cols":1,"buttons":[{"id":"a","slot":0,"label":"A","bg":"#000","fg":"#fff"}]}""",
        ) as Layout
        assertEquals("tap", m.buttons[0].mode)
    }

    @Test fun unknownServerTypeDecodesToNull() {
        assertNull(Protocol.decodeServer("""{"type":"future","x":1}"""))
        assertNull(Protocol.decodeServer("not json"))
    }

    @Test fun unknownOrMissingFaceKindDecodesAsNone() {
        fun face(f: String) = (Protocol.decodeServer(
            """{"type":"layout","pageId":"p","rows":1,"cols":1,"buttons":[{"id":"a","slot":0,"label":"A",$f"bg":"#000","fg":"#fff"}]}""",
        ) as Layout).buttons[0].face
        assertEquals(FaceView.None, face(""""face":{"kind":"hologram","x":1},"""))
        assertEquals(FaceView.None, face(""""face":{"text":"x"},"""))
        assertEquals(FaceView.None, face(""))
    }

    @Test fun unknownModeDecodesAsTap() {
        fun mode(m: String) = (Protocol.decodeServer(
            """{"type":"layout","pageId":"p","rows":1,"cols":1,"buttons":[{"id":"a","slot":0,"label":"A","mode":"$m","bg":"#000","fg":"#fff"}]}""",
        ) as Layout).buttons[0].mode
        assertEquals("tap", mode("knob"))
        assertEquals("slider", mode("slider"))
        assertEquals("hold", mode("hold"))
    }

    @Test fun stateAndSetLevelDecode() {
        val s = Protocol.decodeServer(
            File(javaClass.classLoader!!.getResource("server.state.json")!!.toURI()).readText(),
        ) as State
        assertEquals(3, s.buttons.size)
        assertEquals(35, s.buttons[1].level)
        assertEquals(FaceView.Glyph("\u25CF"), s.buttons[0].face)
        assertTrue(s.buttons[2].unavailable)
        assertEquals(SetLevel("vol", "main", 35), Protocol.decodeClient("""{"type":"setLevel","buttonId":"vol","pageId":"main","value":35}"""))
    }
}
