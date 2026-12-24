package io.github.rickymta.deckstudio.panel

import io.github.rickymta.deckstudio.protocol.Todo
import io.github.rickymta.deckstudio.protocol.Weather
import io.github.rickymta.deckstudio.protocol.WeatherDay
import io.github.rickymta.deckstudio.protocol.WeatherNow
import io.github.rickymta.deckstudio.protocol.WeatherPlace
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Locale

class WidgetTextTest {
    @Test fun status_line_leaves_out_what_is_unknown() {
        assertEquals("DESK · 12 ms · 80%", WidgetText.status("DESK", 12, 80 to false))
        assertEquals("DESK · 80%", WidgetText.status("DESK", null, 80 to true))
        assertEquals("80%", WidgetText.status(null, null, 80 to false))
        assertEquals("", WidgetText.status(null, null, null))
    }

    private fun parts(s: String) = WidgetText.valueParts(s).map { it.text to it.unit }

    @Test fun units_of_a_value_are_told_from_its_digits() {
        assertEquals(listOf("12" to false, "d" to true, "4" to false, "h" to true), parts("12d 4h"))
        assertEquals(listOf("4:59" to false), parts("4:59"))
        assertEquals(listOf("Done" to false), parts("Done"))
        assertEquals(listOf("—" to false), parts("—"))
    }

    @Test fun weather_condition() {
        assertEquals("Clear", WidgetText.condition(0))
        assertEquals("Cloudy", WidgetText.condition(3))
        assertEquals("Thunderstorm", WidgetText.condition(95))
        assertEquals("Unknown", WidgetText.condition(42))
    }

    private fun weather(days: Int) = Weather(
        WeatherPlace("Da Nang", "Vietnam"),
        WeatherNow(28.5, 1, 11.6, true),
        List(days) { WeatherDay("2027-01-0${it + 1}", 3, 30.4 + it, 22.5) },
        0,
    )

    @Test fun weather_texts() {
        val m = WeatherModel.of(weather(7), forecast = true, now = 0, locale = Locale.US)
        assertEquals("29°", m.temp)
        assertEquals("Partly cloudy", m.condition)
        assertEquals("30° / 23°", m.range)
        assertEquals("Da Nang · 30° / 23°", m.placeLine)
        assertEquals("12 km/h", m.wind)
        assertEquals(5, m.days.size)
        assertEquals(WeatherModel.Day("Sat", 3, "31°", "23°"), m.days[1])
    }

    @Test fun weather_without_days_or_forecast() {
        assertEquals("", WeatherModel.of(weather(0), forecast = true, now = 0, locale = Locale.US).range)
        assertEquals("Da Nang", WeatherModel.of(weather(0), forecast = true, now = 0, locale = Locale.US).placeLine)
        val m = WeatherModel.of(weather(5), forecast = false, now = 0, locale = Locale.US)
        assertEquals("30° / 23°", m.range)
        assertTrue(m.days.isEmpty())
    }

    @Test fun weather_says_when_it_is_old() {
        val hour = 3_600_000L
        fun at(now: Long) = WeatherModel.of(weather(5), forecast = true, now = now, locale = Locale.US)
        assertNull(at(3 * hour).age)
        assertEquals("updated 3 h ago", at(3 * hour + 1).age)
        // Equal models are not redrawn: it changes only with the shown hour.
        assertEquals(at(hour), at(2 * hour))
        assertEquals(at(5 * hour), at(5 * hour + 1000))
        assertNotEquals(at(5 * hour), at(6 * hour))
    }

    @Test fun forecast_days_are_in_the_phones_language() {
        assertEquals("ven.", WeatherModel.of(weather(1), forecast = true, now = 0, locale = Locale.FRANCE).days[0].name)
    }

    @Test fun battery_is_low_from_20_percent_unless_charging() {
        assertTrue(WidgetText.batteryLow(20, false))
        assertFalse(WidgetText.batteryLow(21, false))
        assertFalse(WidgetText.batteryLow(5, true))
    }

    private val todos = listOf(
        Todo("a", "Done one", "", null, done = true, order = 0),
        Todo("b", "Second", "\n  a note \nmore", "2026-12-31", "16:30", done = false, order = 2),
        Todo("c", "First", "call back", null, done = false, order = 1),
    )

    @Test fun todo_rows_are_open_first_with_their_due_date() {
        assertEquals(
            listOf(
                TodoRows.Row("c", "First", null, "call back", false),
                TodoRows.Row("b", "Second", "Due 31/12 16:30", "a note", false),
                TodoRows.Row("a", "Done one", null, null, true),
            ),
            TodoRows.of(todos, showDone = true),
        )
        assertEquals(listOf("c", "b"), TodoRows.of(todos, showDone = false).map { it.id })
    }

    @Test fun the_note_is_only_on_a_second_line() {
        val rows = TodoRows.of(todos, showDone = true)
        assertEquals(listOf("call back", "Due 31/12 16:30 · a note", null), rows.map { it.detail(stacked = true) })
        assertEquals(listOf(null, "Due 31/12 16:30", null), rows.map { it.detail(stacked = false) })
    }

    @Test fun due_date_goes_under_the_title_only_in_a_narrow_tall_list() {
        assertTrue(TodoRows.stacked(4, 4))
        assertFalse(TodoRows.stacked(6, 4))
        assertFalse(TodoRows.stacked(4, 3))
    }

    @Test fun todo_scroll_range_and_row_under_a_finger() {
        assertEquals(0f, TodoRows.maxScroll(3, 40f, 120f), 0f)
        assertEquals(80f, TodoRows.maxScroll(5, 40f, 120f), 0f)
        assertEquals(0, TodoRows.at(39f, 0f, 40f, 5))
        assertEquals(2, TodoRows.at(10f, 75f, 40f, 5))
        assertEquals(-1, TodoRows.at(81f, 0f, 40f, 2))
        assertEquals(-1, TodoRows.at(-1f, 0f, 40f, 2))
    }
}
