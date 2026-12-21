package io.github.rickymta.deckstudio.slides

import java.util.Calendar
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CalendarMonthTest {
    private fun day(y: Int, m0: Int, d: Int) = Calendar.getInstance().apply { clear(); set(y, m0, d) }

    private fun inMonthDays(rows: List<List<CalendarMonth.Cell>>) = rows.flatten().filter { it.inMonth }.map { it.day }

    @Test fun leapFebruary2028Has29Days() {
        val rows = CalendarMonth.build(2028, Calendar.FEBRUARY, Calendar.MONDAY, day(2028, Calendar.JANUARY, 1), emptySet())
        assertEquals((1..29).toList(), inMonthDays(rows))
    }

    @Test fun alwaysSixRowsOfSeven() {
        for (m in 0..11) {
            val rows = CalendarMonth.build(2026, m, Calendar.MONDAY, day(2026, 0, 1), emptySet())
            assertEquals(6, rows.size)
            assertTrue(rows.all { it.size == 7 })
        }
    }

    @Test fun mondayStartPutsDec2026Monday30thFirst() {
        // 1 Dec 2026 is a Tuesday: Monday-first grid starts with 30 Nov
        val rows = CalendarMonth.build(2026, Calendar.DECEMBER, Calendar.MONDAY, day(2026, Calendar.DECEMBER, 21), emptySet())
        assertEquals(30, rows[0][0].day)
        assertFalse(rows[0][0].inMonth)
        assertEquals(1, rows[0][1].day)
        assertTrue(rows[0][1].inMonth)
        // Saturday and Sunday are the last two columns
        assertTrue(rows[0][5].weekend && rows[0][6].weekend)
        assertFalse(rows[0][4].weekend)
    }

    @Test fun sundayStartPutsDec2026Sunday29thFirst() {
        val rows = CalendarMonth.build(2026, Calendar.DECEMBER, Calendar.SUNDAY, day(2026, Calendar.DECEMBER, 21), emptySet())
        assertEquals(29, rows[0][0].day)
        assertFalse(rows[0][0].inMonth)
        assertTrue(rows[0][0].weekend) // Sunday
        assertTrue(rows[0][6].weekend) // Saturday
        assertEquals(1, rows[0][2].day)
    }

    @Test fun firstDayOnTheFirstColumnHasNoLeadingCells() {
        // 1 Feb 2027 is a Monday
        val rows = CalendarMonth.build(2027, Calendar.FEBRUARY, Calendar.MONDAY, day(2027, 0, 1), emptySet())
        assertEquals(1, rows[0][0].day)
        assertTrue(rows[0][0].inMonth)
    }

    @Test fun todayIsMarkedOnlyInItsMonth() {
        val today = day(2026, Calendar.DECEMBER, 21)
        val dec = CalendarMonth.build(2026, Calendar.DECEMBER, Calendar.MONDAY, today, emptySet()).flatten()
        assertEquals(listOf(21), dec.filter { it.isToday }.map { it.day })
        val jan = CalendarMonth.build(2027, Calendar.JANUARY, Calendar.MONDAY, today, emptySet()).flatten()
        // 21 Dec is not shown in January's grid; no cell may claim to be today
        assertTrue(jan.none { it.isToday })
    }

    @Test fun todayAlsoMarkedWhenShownAsOutOfMonthCell() {
        // January 2027 (Monday first) starts 28 Dec, so 28..31 Dec are visible leading cells
        val today = day(2026, Calendar.DECEMBER, 31)
        val jan = CalendarMonth.build(2027, Calendar.JANUARY, Calendar.MONDAY, today, emptySet()).flatten()
        val t = jan.filter { it.isToday }
        assertEquals(1, t.size)
        assertFalse(t[0].inMonth)
    }

    @Test fun hasTodoComesFromDueDates() {
        val rows = CalendarMonth.build(2026, Calendar.DECEMBER, Calendar.MONDAY, day(2026, Calendar.DECEMBER, 21), setOf("2026-12-23", "2026-12-31"))
        val flat = rows.flatten().filter { it.inMonth }
        assertEquals(listOf(23, 31), flat.filter { it.hasTodo }.map { it.day })
    }

    @Test fun dueDateOfNeighbourMonthMarksOutOfMonthCell() {
        val rows = CalendarMonth.build(2026, Calendar.DECEMBER, Calendar.MONDAY, day(2026, 0, 1), setOf("2026-11-30"))
        assertTrue(rows[0][0].hasTodo)
        assertFalse(rows[0][0].inMonth)
    }
}
