package io.github.rickymta.deckstudio.alerts

import io.github.rickymta.deckstudio.protocol.Alerts
import io.github.rickymta.deckstudio.protocol.Todo
import org.junit.Test
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue

class ReminderStoreTest {
    private class MemoryKeyValue : KeyValue {
        val map = HashMap<String, String?>()
        override fun getString(k: String): String? = map[k]
        override fun putString(k: String, v: String?) {
            if (v == null) map.remove(k) else map[k] = v
        }
    }

    private fun todo(id: String, due: String? = "2026-12-24", dueTime: String? = "14:30") =
        Todo(id = id, title = "T$id", note = "", due = due, dueTime = dueTime, done = false, order = 1)

    @Test
    fun defaultsWhenNeverReceived() {
        val s = ReminderStore(MemoryKeyValue())
        assertNull(s.agentId())
        assertEquals(Alerts(), s.alerts())
        assertTrue(s.todos().isEmpty())
        assertTrue(s.fired().isEmpty())
    }

    @Test
    fun firedSurvivesReload() {
        val kv = MemoryKeyValue()
        val a = ReminderStore(kv)
        a.saveAgenda("A", listOf(todo("1")))
        a.saveAlerts("A", Alerts(leadMinutes = 15, batteryFirst = 25))
        a.saveFired(setOf("1|2026-12-24|14:30|lead"))
        val b = ReminderStore(kv)
        assertEquals("A", b.agentId())
        assertEquals(setOf("1|2026-12-24|14:30|lead"), b.fired())
        assertEquals(listOf(todo("1")), b.todos())
        assertEquals(Alerts(leadMinutes = 15, batteryFirst = 25), b.alerts())
    }

    @Test
    fun otherAgentWipes() {
        val s = ReminderStore(MemoryKeyValue())
        s.saveAgenda("A", listOf(todo("1")))
        s.saveAlerts("A", Alerts(todoReminders = false))
        s.saveFired(setOf("k"))
        s.saveAgenda("B", listOf(todo("2")))
        assertEquals("B", s.agentId())
        assertEquals(listOf(todo("2")), s.todos())
        assertTrue(s.fired().isEmpty())
        assertEquals(Alerts(), s.alerts())
    }

    @Test
    fun otherAgentWipesViaAlerts() {
        val s = ReminderStore(MemoryKeyValue())
        s.saveAgenda("A", listOf(todo("1")))
        s.saveFired(setOf("k"))
        s.saveAlerts("B", Alerts(batteryAlerts = false))
        assertEquals("B", s.agentId())
        assertTrue(s.todos().isEmpty())
        assertTrue(s.fired().isEmpty())
        assertEquals(Alerts(batteryAlerts = false), s.alerts())
    }

    @Test
    fun sameAgentKeepsFired() {
        val s = ReminderStore(MemoryKeyValue())
        s.saveAgenda("A", listOf(todo("1")))
        s.saveFired(setOf("k"))
        s.saveAgenda("A", listOf(todo("1"), todo("2")))
        assertEquals(setOf("k"), s.fired())
    }

    @Test
    fun batteryWarnedPersistsAndWipes() {
        val kv = MemoryKeyValue()
        val a = ReminderStore(kv)
        assertEquals(false to false, a.batteryWarned())
        a.saveBatteryWarned(true, false)
        assertEquals(true to false, ReminderStore(kv).batteryWarned())
        a.saveBatteryWarned(true, true)
        assertEquals(true to true, ReminderStore(kv).batteryWarned())
        a.saveBatteryWarned(false, false)
        assertEquals(false to false, ReminderStore(kv).batteryWarned())
        a.saveBatteryWarned(true, true)
        a.wipe()
        assertEquals(false to false, a.batteryWarned())
    }

    @Test
    fun wipeClearsAll() {
        val s = ReminderStore(MemoryKeyValue())
        s.saveAgenda("A", listOf(todo("1")))
        s.saveAlerts("A", Alerts(todoReminders = false))
        s.saveFired(setOf("k"))
        s.wipe()
        assertNull(s.agentId())
        assertTrue(s.todos().isEmpty())
        assertTrue(s.fired().isEmpty())
        assertEquals(Alerts(), s.alerts())
    }

    @Test
    fun corruptJsonFallsBackToEmpty() {
        val kv = MemoryKeyValue()
        kv.putString("todos", "{not json")
        kv.putString("alerts", "[1,2")
        kv.putString("fired", "oops")
        val s = ReminderStore(kv)
        assertTrue(s.todos().isEmpty())
        assertEquals(Alerts(), s.alerts())
        assertTrue(s.fired().isEmpty())
    }
}
