package io.github.rickymta.deckstudio.alerts

import io.github.rickymta.deckstudio.protocol.Alerts
import io.github.rickymta.deckstudio.protocol.Protocol
import io.github.rickymta.deckstudio.protocol.Todo
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Runs `protocol/fixtures/alerts.cases.json`, the table shared with the Rust `alerts` tests. */
class AlertRulesTest {
    private val table: JsonObject by lazy {
        val text = javaClass.classLoader!!.getResource("alerts.cases.json")!!.readText()
        Protocol.json.parseToJsonElement(text).jsonObject
    }

    private fun settings(case: JsonObject): Alerts =
        case["settings"]?.let { Protocol.json.decodeFromJsonElement(Alerts.serializer(), it) } ?: Alerts()

    private fun JsonElement.strOrNull(): String? = if (this is JsonNull) null else jsonPrimitive.content

    private fun keys(vararg k: String): Set<String> = k.toSet()

    private fun todo(id: String, due: String?, dueTime: String? = null, done: Boolean = false) =
        Todo(id, "t", "", due, dueTime, done, 0)

    @Test fun reminderCasesMatchTable() {
        val list = table["reminders"]!!.jsonArray
        assertTrue(list.size >= 25)
        for (el in list) {
            val c = el.jsonObject
            val name = c["name"]!!.jsonPrimitive.content
            val s = settings(c)
            val todos = c["todos"]!!.jsonArray.map { Protocol.json.decodeFromJsonElement(Todo.serializer(), it) }
            val fired = c["fired"]!!.jsonArray.map { it.jsonPrimitive.content }.toSet()
            val now = AlertRules.parseLocal(c["now"]!!.jsonPrimitive.content)
            assertTrue(name, now != null)

            val got = AlertRules.dueFirings(todos, s, fired, now!!)
            val want = c["expect"]!!.jsonArray
            assertEquals("$name: firing count", want.size, got.size)
            for ((g, w) in got.zip(want)) {
                val wo = w.jsonObject
                assertEquals("$name: todoId", wo["todoId"]!!.jsonPrimitive.content, g.todoId)
                assertEquals("$name: kind", wo["kind"]!!.jsonPrimitive.content, g.kind.key)
                assertEquals("$name: title", wo["title"]!!.jsonPrimitive.content, g.title)
                assertEquals("$name: body", wo["body"]!!.jsonPrimitive.content, g.body)
                assertEquals("$name: mark", wo["mark"]!!.jsonArray.map { it.jsonPrimitive.content }, g.mark)
            }

            val wantNext = c["next"]!!.strOrNull()?.let { AlertRules.parseLocal(it) }
            assertEquals("$name: next", wantNext, AlertRules.nextPoint(todos, s, fired, now))
        }
    }

    @Test fun batteryCasesMatchTable() {
        for (el in table["battery"]!!.jsonArray) {
            val c = el.jsonObject
            val name = c["name"]!!.jsonPrimitive.content
            val s = settings(c)
            val readings = c["readings"]!!.jsonArray
            val expect = c["expect"]!!.jsonArray
            assertEquals(name, readings.size, expect.size)
            val watch = BatteryWatch()
            for ((i, pair) in readings.zip(expect).withIndex()) {
                val r = pair.first as JsonArray
                val pct = r[0].jsonPrimitive.int
                val charging = r[1].jsonPrimitive.boolean
                val got = when (watch.onReading(pct, charging, s)) {
                    BatteryAlert.First -> "first"
                    BatteryAlert.Second -> "second"
                    null -> null
                }
                assertEquals("$name: reading #$i ($pct%, charging=$charging)", pair.second.strOrNull(), got)
            }
        }
    }

    @Test fun localMinuteKnownValues() {
        assertEquals(0L, AlertRules.localMinute(1970, 1, 1, 0, 0))
        assertEquals(11017L * 1440, AlertRules.localMinute(2000, 3, 1, 0, 0))
        assertEquals(-1L, AlertRules.localMinute(1969, 12, 31, 23, 59))
        assertEquals(870L, AlertRules.localMinute(2026, 12, 23, 14, 30) - AlertRules.localMinute(2026, 12, 23, 0, 0))
        assertEquals(
            2L * 1440,
            AlertRules.localMinute(2028, 3, 1, 0, 0) - AlertRules.localMinute(2028, 2, 28, 0, 0),
        )
    }

    @Test fun civilRoundTrip() {
        for ((from, to) in listOf(
            AlertRules.localMinute(2026, 12, 31, 0, 0) to AlertRules.localMinute(2027, 1, 1, 23, 59),
            AlertRules.localMinute(2028, 2, 28, 0, 0) to AlertRules.localMinute(2028, 3, 1, 23, 59),
        )) {
            var m = from
            while (m <= to) {
                val c = AlertRules.civilFromMinute(m)
                assertEquals(m, AlertRules.localMinute(c[0], c[1], c[2], c[3], c[4]))
                m += 7
            }
        }
        val leap = AlertRules.civilFromMinute(AlertRules.localMinute(2028, 2, 29, 12, 5))
        assertEquals(listOf(2028, 2, 29, 12, 5), leap.toList())
        assertEquals(listOf(1969, 12, 31, 23, 59), AlertRules.civilFromMinute(-1).toList())
    }

    @Test fun parseLocalRejectsBadInput() {
        assertEquals(AlertRules.localMinute(2026, 12, 23, 14, 30), AlertRules.parseLocal("2026-12-23T14:30"))
        for (bad in listOf(
            "", "2026-12-23", "2026-12-23 14:30", "2026-12-23T24:00", "2026-12-23T9:05",
            "2026-02-30T10:00", "2026-13-01T10:00", "2026-12-23T14:30:00",
        )) {
            assertNull(bad, AlertRules.parseLocal(bad))
        }
    }

    @Test fun pointsFollowTheTodoShape() {
        val s = Alerts()
        var p = AlertRules.reminderPoints(todo("a", "2026-12-23"), s)
        assertEquals(2, p.size)
        assertEquals("a|2026-12-23||dayBefore", p[0].key)
        assertEquals(AlertRules.localMinute(2026, 12, 22, 9, 0), p[0].at)
        assertEquals("a|2026-12-23||dueDay", p[1].key)
        assertEquals(AlertRules.localMinute(2026, 12, 23, 9, 0), p[1].at)
        assertEquals(AlertRules.localMinute(2026, 12, 24, 0, 0), p[1].deadline)

        p = AlertRules.reminderPoints(todo("a", "2026-12-23", "14:30"), s)
        assertEquals(1, p.size)
        assertEquals(ReminderKind.Lead, p[0].kind)
        assertEquals(AlertRules.localMinute(2026, 12, 23, 14, 0), p[0].at)
        assertEquals(AlertRules.localMinute(2026, 12, 23, 14, 45), p[0].deadline)

        assertTrue(AlertRules.reminderPoints(todo("a", "2026-12-23", done = true), s).isEmpty())
        assertTrue(AlertRules.reminderPoints(todo("a", null), s).isEmpty())
    }

    @Test fun pruneDropsGoneAndExpired() {
        val s = Alerts()
        val todos = listOf(todo("a", "2026-12-23"))
        val fired = keys(
            "a|2026-12-23||dayBefore",
            "a|2026-12-23||dueDay",
            "a|2026-12-20||dueDay", // old date: no longer a current point
            "gone|2026-12-23||dueDay",
        )
        val now = AlertRules.localMinute(2026, 12, 23, 10, 0)
        assertEquals(keys("a|2026-12-23||dayBefore", "a|2026-12-23||dueDay"), AlertRules.pruneFired(fired, todos, s, now))
        assertTrue(AlertRules.pruneFired(fired, todos, s, AlertRules.localMinute(2026, 12, 24, 0, 0)).isEmpty())
    }

    @Test fun pruneKeepsKeysOfDoneTodoUntilDeadline() {
        val s = Alerts()
        val todos = listOf(todo("a", "2026-12-23", done = true))
        val fired = keys("a|2026-12-23||dayBefore", "a|2026-12-23||dueDay")
        assertEquals(fired, AlertRules.pruneFired(fired, todos, s, AlertRules.localMinute(2026, 12, 23, 10, 0)))
        assertTrue(AlertRules.pruneFired(fired, todos, s, AlertRules.localMinute(2026, 12, 24, 0, 0)).isEmpty())
        val timed = listOf(todo("t", "2026-12-23", "14:30", done = true))
        val f = keys("t|2026-12-23|14:30|lead")
        assertEquals(f, AlertRules.pruneFired(f, timed, s, AlertRules.localMinute(2026, 12, 23, 14, 44)))
        assertTrue(AlertRules.pruneFired(f, timed, s, AlertRules.localMinute(2026, 12, 23, 14, 45)).isEmpty())
    }

    @Test fun pruneKeepsKeysWhileRemindersOff() {
        val off = Alerts(todoReminders = false)
        val todos = listOf(todo("a", "2026-12-23"))
        val fired = keys("a|2026-12-23||dueDay")
        assertEquals(fired, AlertRules.pruneFired(fired, todos, off, AlertRules.localMinute(2026, 12, 23, 10, 0)))
    }

    @Test fun batteryOffStillTracksState() {
        val off = Alerts(batteryAlerts = false)
        val on = Alerts()
        val w = BatteryWatch()
        assertNull(w.onReading(18, false, off))
        // Turning alerts on later does not re-announce a level already passed.
        assertNull(w.onReading(17, false, on))
        assertEquals(BatteryAlert.Second, w.onReading(9, false, on))
    }

    @Test fun batteryText() {
        assertEquals("Battery low: 18%" to "Plug in your phone to keep the deck running.", AlertRules.batteryTextPhone(18))
    }

    /** The DD/MM body branch is unreachable through the table (lead is at most a day), so test it directly. */
    @Test fun farDueDayShowsDdMm() {
        val now = AlertRules.localMinute(2026, 12, 23, 9, 0)
        val due = AlertRules.localMinute(2027, 1, 5, 8, 0)
        assertEquals("05/01 at 08:00", AlertRules.leadBody(due, now, ""))
        assertEquals("05/01 at 08:00 · bring it", AlertRules.leadBody(due, now, "bring it"))
    }

    @Test fun monthDayRoundTrip() {
        for ((y, m, d) in listOf(Triple(1970, 1, 1), Triple(2000, 2, 29), Triple(2026, 12, 31), Triple(2028, 2, 29))) {
            val c = AlertRules.civilFromMinute(AlertRules.localMinute(y, m, d, 0, 0))
            assertEquals(listOf(y, m, d), c.take(3))
        }
    }
}
