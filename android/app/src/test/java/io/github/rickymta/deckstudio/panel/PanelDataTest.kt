package io.github.rickymta.deckstudio.panel

import io.github.rickymta.deckstudio.panel.PanelData.Kind
import io.github.rickymta.deckstudio.protocol.Media
import io.github.rickymta.deckstudio.protocol.Procs
import io.github.rickymta.deckstudio.protocol.StatsPoint
import io.github.rickymta.deckstudio.protocol.Todo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PanelDataTest {
    @Test fun only_listeners_of_the_kind_are_told_until_they_unsubscribe() {
        val data = PanelData()
        val seen = ArrayList<String>()
        val stop = data.listen(setOf(Kind.STATS, Kind.CLOCK)) { seen += "a" }
        data.listen(setOf(Kind.CLOCK)) { seen += "b" }
        data.changed(Kind.STATS)
        data.changed(Kind.TODOS)
        assertEquals(listOf("a"), seen)
        data.changed(Kind.CLOCK)
        assertEquals(listOf("a", "a", "b"), seen)
        stop()
        data.changed(Kind.CLOCK)
        assertEquals(listOf("a", "a", "b", "b"), seen)
    }

    @Test fun a_listener_may_unsubscribe_while_being_told() {
        val data = PanelData()
        var calls = 0
        var stop = {}
        stop = data.listen(setOf(Kind.CLOCK)) { calls++; stop() }
        data.listen(setOf(Kind.CLOCK)) { calls++ }
        data.changed(Kind.CLOCK)
        data.changed(Kind.CLOCK)
        assertEquals(3, calls)
    }

    @Test fun clear_forgets_the_session_but_not_the_phones_battery_and_redraws_everyone_once() {
        val data = PanelData()
        data.agentName = "PC"
        data.latencyMs = 5
        data.battery = 80 to true
        data.buffer.add(StatsPoint(1, 1.0, null, null, null, null, null, null))
        data.todos = listOf(Todo("t", "Title", "", null, null, false, 0))
        data.procs = Procs(emptyList(), emptyList())
        data.media = Media(title = "Song")
        data.mediaReceivedAt = 9
        var calls = 0
        data.listen(setOf(Kind.STATS, Kind.MEDIA)) { calls++ }
        data.clear()
        assertNull(data.agentName)
        assertNull(data.latencyMs)
        assertNull(data.stats)
        assertNull(data.weather)
        assertNull(data.procs)
        assertNull(data.media)
        assertEquals(0L, data.mediaReceivedAt)
        assertEquals(0, data.buffer.size)
        assertTrue(data.todos.isEmpty())
        assertEquals(80 to true, data.battery)
        assertEquals(1, calls)
    }
}
