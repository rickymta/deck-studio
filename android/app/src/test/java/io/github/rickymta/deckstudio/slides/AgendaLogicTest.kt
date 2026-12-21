package io.github.rickymta.deckstudio.slides

import io.github.rickymta.deckstudio.protocol.Todo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

class AgendaLogicTest {
    private fun todo(id: String, order: Long, done: Boolean = false, due: String? = null) =
        Todo(id, "t$id", "", due, done = done, order = order)

    @Test fun orderBeyondIntRangeDecodes() {
        val m = io.github.rickymta.deckstudio.protocol.Protocol.decodeServer(
            """{"type":"agenda","todos":[{"id":"a","title":"t","note":"","due":null,"done":false,"order":4294967295}]}""",
        ) as io.github.rickymta.deckstudio.protocol.Agenda
        assertEquals(4294967295L, m.todos[0].order)
    }

    @Test fun undoneFirstThenByOrder() {
        val sorted = AgendaLogic.sorted(listOf(todo("a", 0, done = true), todo("b", 2), todo("c", 1), todo("d", 3, done = true)))
        assertEquals(listOf("c", "b", "a", "d"), sorted.map { it.id })
    }

    @Test fun toggledChangesOnlyTheTargetAndKeepsOthers() {
        val a = todo("a", 0)
        val b = todo("b", 1)
        val out = AgendaLogic.toggled(listOf(a, b), "b", true)
        assertSame(a, out[0])
        assertEquals(true, out[1].done)
        assertEquals(listOf(a, b), AgendaLogic.toggled(listOf(a, b), "zzz", true))
    }

    @Test fun dueDatesOnlyOfUndoneTodos() {
        val s = AgendaLogic.dueDates(listOf(todo("a", 0, due = "2026-12-23"), todo("b", 1, done = true, due = "2026-12-24"), todo("c", 2)))
        assertEquals(setOf("2026-12-23"), s)
    }

    @Test fun updatedAgoHiddenWithinThreeHours() {
        val now = 100_000_000L
        assertNull(AgendaLogic.updatedAgo(now - 60_000L, now))
        assertNull(AgendaLogic.updatedAgo(now - 3 * 3_600_000L, now)) // exactly 3 h is not older than 3 h
        assertNull(AgendaLogic.updatedAgo(now + 5_000L, now)) // clock skew
    }

    @Test fun updatedAgoShowsWholeHours() {
        val now = 1_000_000_000L
        assertEquals("updated 3 h ago", AgendaLogic.updatedAgo(now - 3 * 3_600_000L - 1, now))
        assertEquals("updated 5 h ago", AgendaLogic.updatedAgo(now - 5 * 3_600_000L - 30 * 60_000L, now))
        assertEquals("updated 26 h ago", AgendaLogic.updatedAgo(now - 26 * 3_600_000L, now))
    }

    @Test fun dueLabelIsDayMonth() {
        assertEquals("Due 23/12", AgendaLogic.dueLabel("2026-12-23"))
        assertNull(AgendaLogic.dueLabel(null))
        assertNull(AgendaLogic.dueLabel("garbage"))
    }

    @Test fun dueLabelWithTime() {
        assertEquals("Due 23/12 14:30", AgendaLogic.dueLabel("2026-12-23", "14:30"))
        assertEquals("Due 23/12", AgendaLogic.dueLabel("2026-12-23", null))
        assertNull(AgendaLogic.dueLabel(null, "14:30"))
    }

    @Test fun dayOfWeekOfIsoDate() {
        assertEquals(java.util.Calendar.MONDAY, AgendaLogic.dayOfWeek("2026-12-21"))
        assertEquals(java.util.Calendar.TUESDAY, AgendaLogic.dayOfWeek("2026-12-22"))
        assertNull(AgendaLogic.dayOfWeek("nope"))
        assertNull(AgendaLogic.dayOfWeek("2026-13-01"))
    }
}
