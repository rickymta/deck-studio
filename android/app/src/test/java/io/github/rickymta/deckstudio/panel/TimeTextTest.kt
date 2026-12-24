package io.github.rickymta.deckstudio.panel

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.util.Calendar
import java.util.Locale
import java.util.TimeZone

class TimeTextTest {
    private val utc = TimeZone.getTimeZone("UTC")
    private val min = 60_000L
    private val hour = 60 * min
    private val day = 24 * hour

    /** 2027-01-01T00:00Z, a Friday. */
    private val newYear = 1_798_761_600_000L

    @Test fun countdown_like_the_desktop_preview() {
        assertEquals("12d 4h", TimeText.countdown(newYear + 12 * day + 4 * hour, newYear))
        assertEquals("3h 05m", TimeText.countdown(newYear + 3 * hour + 5 * min, newYear))
        assertEquals("4:59", TimeText.countdown(newYear + 4 * min + 59_000, newYear))
        assertEquals("Done", TimeText.countdown(newYear - 1, newYear))
        assertEquals("Done", TimeText.countdown(newYear, newYear))
    }

    @Test fun countdown_changes_unit_exactly_at_a_day_and_an_hour() {
        assertEquals("1d 0h", TimeText.countdown(newYear + day, newYear))
        assertEquals("23h 59m", TimeText.countdown(newYear + day - 1, newYear))
        assertEquals("1h 00m", TimeText.countdown(newYear + hour, newYear))
        assertEquals("59:59", TimeText.countdown(newYear + hour - 1, newYear))
        assertEquals("0:00", TimeText.countdown(newYear + 1, newYear))
    }

    @Test fun parse_target_is_local_to_the_zone() {
        assertEquals(1_798_786_800_000L, TimeText.parseTarget("2027-01-01T07:00", utc))
        assertEquals(newYear, TimeText.parseTarget("2027-01-01T07:00", TimeZone.getTimeZone("Asia/Ho_Chi_Minh")))
    }

    @Test fun parse_target_refuses_what_is_not_a_real_time() {
        for (s in listOf("", "soon", "2027-01-01", "2027-01-01T07:00:00", "2027-13-01T07:00", "2027-02-29T07:00", "2027-01-00T07:00", "2027-01-01T24:00", "2027-01-01T07:60")) {
            assertNull(s, TimeText.parseTarget(s, utc))
        }
    }

    @Test fun parse_target_inside_a_daylight_saving_gap_is_still_a_time() {
        // 02:30 does not exist in New York on 14 March 2027; it is read as 03:30 EDT.
        assertEquals(newYear + 72 * day + 7 * hour + 30 * min, TimeText.parseTarget("2027-03-14T02:30", TimeZone.getTimeZone("America/New_York")))
    }

    @Test fun zone_time() {
        assertEquals("07:00", TimeText.zoneTime("Asia/Ho_Chi_Minh", newYear, false))
        assertEquals("7:00 AM", TimeText.zoneTime("Asia/Ho_Chi_Minh", newYear, true))
        assertEquals("00:05", TimeText.zoneTime("UTC", newYear + 5 * min, false))
        assertEquals("12:05 AM", TimeText.zoneTime("UTC", newYear + 5 * min, true))
        assertNull(TimeText.zoneTime("Nope/Zone", newYear, false))
        assertNull(TimeText.zoneTime("", newYear, false))
    }

    @Test fun clock() {
        val evening = newYear + 20 * hour + 31 * min + 5_000
        assertEquals("20:31" to "05", TimeText.clock(evening, utc, false))
        assertEquals("8:31" to "05", TimeText.clock(evening, utc, true))
        assertEquals("07:00" to "00", TimeText.clock(newYear + 7 * hour, utc, false))
        assertEquals("12:00" to "00", TimeText.clock(newYear, utc, true))
        assertEquals("12:00" to "00", TimeText.clock(newYear + 12 * hour, utc, true))
        assertEquals("PM", TimeText.amPm(evening, utc))
        assertEquals("AM", TimeText.amPm(newYear, utc))
        assertEquals("PM", TimeText.amPm(newYear + 12 * hour, utc))
    }

    @Test fun dates_are_in_the_given_language() {
        assertEquals("Friday, January 1", TimeText.date(newYear, "EEEE, MMMM d", utc, Locale.US))
        assertEquals("Freitag, 1. Januar", TimeText.date(newYear, "EEEE, d. MMMM", utc, Locale.GERMANY))
        assertEquals("01.01 07:00", TimeText.date(newYear, "dd.MM HH:mm", TimeZone.getTimeZone("Asia/Ho_Chi_Minh"), Locale.GERMANY))
        assertEquals("Fri", TimeText.weekday("2027-01-01", Locale.US))
        assertEquals("ven.", TimeText.weekday("2027-01-01", Locale.FRANCE))
        assertEquals("", TimeText.weekday("tomorrow", Locale.US))
    }

    @Test fun weekday_initials_start_on_the_first_day() {
        // The JVM has no one-letter form and writes the names out; Android shortens them.
        assertEquals("MTWTFSS", TimeText.weekdayInitials(Calendar.MONDAY, Locale.US).joinToString("") { it.take(1) })
        assertEquals("SMTWTFS", TimeText.weekdayInitials(Calendar.SUNDAY, Locale.US).joinToString("") { it.take(1) })
        assertEquals("LMMJVSD", TimeText.weekdayInitials(Calendar.MONDAY, Locale.FRANCE).joinToString("") { it.take(1).uppercase() })
    }
}
