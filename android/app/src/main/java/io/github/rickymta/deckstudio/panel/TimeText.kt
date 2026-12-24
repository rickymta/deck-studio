package io.github.rickymta.deckstudio.panel

import io.github.rickymta.deckstudio.slides.AgendaLogic
import java.text.DateFormatSymbols
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale
import java.util.TimeZone

/** Times and dates as the widgets write them. */
object TimeText {
    private const val MINUTE = 60_000L
    private const val HOUR = 60 * MINUTE
    private const val DAY = 24 * HOUR

    /** 1970-01-04T00:00Z */
    private const val A_SUNDAY = 3 * DAY

    private val TARGET = Regex("""(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})""")
    private val zoneIds: Set<String> by lazy { TimeZone.getAvailableIDs().toHashSet() }

    private fun two(n: Number) = n.toString().padStart(2, '0')

    private fun at(ms: Long, zone: TimeZone) = Calendar.getInstance(zone, Locale.US).apply { timeInMillis = ms }

    /** "12d 4h", "3h 05m", "4:59", "Done". */
    fun countdown(targetMs: Long, nowMs: Long): String {
        val left = targetMs - nowMs
        return when {
            left <= 0 -> "Done"
            left >= DAY -> "${left / DAY}d ${left % DAY / HOUR}h"
            left >= HOUR -> "${left / HOUR}h ${two(left % HOUR / MINUTE)}m"
            else -> "${left / MINUTE}:${two(left % MINUTE / 1000)}"
        }
    }

    /** "YYYY-MM-DDTHH:MM" in [zone]; null when it is not a real date and time. */
    fun parseTarget(s: String, zone: TimeZone): Long? {
        val parts = TARGET.matchEntire(s)?.groupValues?.drop(1)?.map(String::toInt) ?: return null
        val (year, month, day, hour, minute) = parts
        if (month !in 1..12 || hour > 23 || minute > 59) return null
        val cal = Calendar.getInstance(zone, Locale.US).apply {
            clear()
            set(year, month - 1, 1)
        }
        if (day !in 1..cal.getActualMaximum(Calendar.DAY_OF_MONTH)) return null
        cal.set(year, month - 1, day, hour, minute)
        return cal.timeInMillis
    }

    /** The time in an IANA zone, "07:00" or "7:00 AM"; null for a zone this phone does not know. */
    fun zoneTime(tz: String, nowMs: Long, hour12: Boolean): String? {
        if (tz !in zoneIds) return null
        val zone = TimeZone.getTimeZone(tz)
        val time = clock(nowMs, zone, hour12).first
        return if (hour12) "$time ${amPm(nowMs, zone)}" else time
    }

    /** "20:31" (or "8:31") to the seconds, "05". */
    fun clock(nowMs: Long, zone: TimeZone, hour12: Boolean): Pair<String, String> {
        val cal = at(nowMs, zone)
        val hour = cal.get(Calendar.HOUR_OF_DAY)
        val shown = if (hour12) (if (hour % 12 == 0) 12 else hour % 12).toString() else two(hour)
        return "$shown:${two(cal.get(Calendar.MINUTE))}" to two(cal.get(Calendar.SECOND))
    }

    fun amPm(nowMs: Long, zone: TimeZone): String = if (at(nowMs, zone).get(Calendar.HOUR_OF_DAY) < 12) "AM" else "PM"

    /** [ms] by a SimpleDateFormat [pattern], names in the language of [locale]. */
    fun date(ms: Long, pattern: String, zone: TimeZone, locale: Locale): String =
        SimpleDateFormat(pattern, locale).apply { timeZone = zone }.format(Date(ms))

    /** "Thu" of a "YYYY-MM-DD"; empty when malformed. */
    fun weekday(date: String, locale: Locale): String =
        AgendaLogic.dayOfWeek(date)?.let { DateFormatSymbols.getInstance(locale).shortWeekdays[it] }.orEmpty()

    /** The shortest names of the seven days from [firstDay] (Calendar.MONDAY or SUNDAY): "M", "T", … */
    fun weekdayInitials(firstDay: Int, locale: Locale): List<String> {
        val utc = TimeZone.getTimeZone("UTC")
        return List(7) { date(A_SUNDAY + (firstDay - Calendar.SUNDAY + it) * DAY, "EEEEE", utc, locale) }
    }
}
