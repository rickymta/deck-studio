package io.github.rickymta.deckstudio.alerts

import io.github.rickymta.deckstudio.protocol.Alerts
import io.github.rickymta.deckstudio.protocol.Todo
import java.util.Locale

enum class ReminderKind(val key: String) { Lead("lead"), DayBefore("dayBefore"), DueDay("dueDay") }

/** One moment a to-do may notify; `at`/`deadline` are local minutes (see [AlertRules]). */
data class ReminderPoint(val key: String, val kind: ReminderKind, val at: Long, val deadline: Long)

data class Firing(
    val todoId: String,
    val kind: ReminderKind,
    val title: String,
    val body: String,
    /** Keys to add to the fired set (all of the to-do's points already reached). */
    val mark: List<String>,
)

enum class BatteryAlert { First, Second }

/**
 * Per-phone low-battery state. State is updated even when alerts are off. [onChange] is called with
 * (warnedFirst, warnedSecond) whenever the flags change, so the caller can persist them.
 */
class BatteryWatch(
    warnedFirst: Boolean = false,
    warnedSecond: Boolean = false,
    private val onChange: (Boolean, Boolean) -> Unit = { _, _ -> },
) {
    private var warnedFirst = warnedFirst
    private var warnedSecond = warnedSecond

    private fun set(first: Boolean, second: Boolean) {
        if (first == warnedFirst && second == warnedSecond) return
        warnedFirst = first
        warnedSecond = second
        onChange(first, second)
    }

    fun onReading(pct: Int, charging: Boolean, s: Alerts): BatteryAlert? {
        val alert: BatteryAlert? = when {
            charging -> {
                set(false, false)
                null
            }
            pct <= s.batterySecond && !warnedSecond -> {
                set(true, true)
                BatteryAlert.Second
            }
            pct <= s.batteryFirst && !warnedFirst -> {
                set(true, warnedSecond)
                BatteryAlert.First
            }
            else -> {
                if (pct > s.batteryFirst) set(false, false)
                null
            }
        }
        return if (s.batteryAlerts) alert else null
    }
}

/**
 * Kotlin twin of the agent's `alerts.rs`; both run `protocol/fixtures/alerts.cases.json`.
 *
 * Everything works in *local wall-clock minutes*: a naive civil count of minutes since
 * `1970-01-01T00:00` with no time zone and no DST. Pure Kotlin (no Android, no java.time).
 */
object AlertRules {
    private const val DAY = 1440L

    /** A timed to-do may still notify this long after its due time (inexact alarms drift). */
    private const val GRACE_MINUTES = 15L
    private const val MAX_TITLE = 60
    private const val MAX_NOTE = 80

    /** Days since 1970-01-01 of a civil date (Howard Hinnant's `days_from_civil`). */
    private fun daysFromCivil(y: Int, m: Int, d: Int): Long {
        val yy = y.toLong() - if (m <= 2) 1 else 0
        val era = Math.floorDiv(yy, 400L)
        val yoe = yy - era * 400
        val mp = ((m + 9) % 12).toLong()
        val doy = (153 * mp + 2) / 5 + d - 1
        val doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
        return era * 146_097 + doe - 719_468
    }

    /** `[y, m, d]` of a day count (Hinnant's `civil_from_days`). */
    private fun civilFromDays(days: Long): IntArray {
        val z = days + 719_468
        val era = Math.floorDiv(z, 146_097L)
        val doe = z - era * 146_097
        val yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365
        val doy = doe - (365 * yoe + yoe / 4 - yoe / 100)
        val mp = (5 * doy + 2) / 153
        val d = (doy - (153 * mp + 2) / 5 + 1).toInt()
        val m = (if (mp < 10) mp + 3 else mp - 9).toInt()
        val y = (yoe + era * 400 + if (m <= 2) 1 else 0).toInt()
        return intArrayOf(y, m, d)
    }

    /** Minutes since `1970-01-01T00:00` local. */
    fun localMinute(y: Int, m: Int, d: Int, hh: Int, mm: Int): Long = daysFromCivil(y, m, d) * DAY + hh * 60L + mm

    /** Inverse of [localMinute]: `[y, m, d, hh, mm]`. */
    fun civilFromMinute(min: Long): IntArray {
        val ymd = civilFromDays(Math.floorDiv(min, DAY))
        val t = Math.floorMod(min, DAY).toInt()
        return intArrayOf(ymd[0], ymd[1], ymd[2], t / 60, t % 60)
    }

    private fun digits(s: String, from: Int, to: Int): Int? {
        var n = 0
        for (i in from until to) {
            val c = s[i]
            if (c !in '0'..'9') return null
            n = n * 10 + (c - '0')
        }
        return n
    }

    private fun isValidDate(s: String): Boolean {
        if (s.length != 10 || s[4] != '-' || s[7] != '-') return false
        val y = digits(s, 0, 4) ?: return false
        val m = digits(s, 5, 7) ?: return false
        val d = digits(s, 8, 10) ?: return false
        val leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
        val days = when (m) {
            1, 3, 5, 7, 8, 10, 12 -> 31
            4, 6, 9, 11 -> 30
            2 -> if (leap) 29 else 28
            else -> return false
        }
        return d in 1..days
    }

    private fun isValidHhmm(s: String): Boolean {
        if (s.length != 5 || s[2] != ':') return false
        val h = digits(s, 0, 2) ?: return false
        val m = digits(s, 3, 5) ?: return false
        return h < 24 && m < 60
    }

    /** Parses `"YYYY-MM-DDTHH:MM"` (a real calendar date, 00:00–23:59). */
    fun parseLocal(s: String): Long? {
        val t = s.indexOf('T')
        if (t < 0) return null
        val date = s.substring(0, t)
        val time = s.substring(t + 1)
        if (!isValidDate(date) || !isValidHhmm(time)) return null
        return localMinute(
            digits(date, 0, 4)!!, digits(date, 5, 7)!!, digits(date, 8, 10)!!,
            digits(time, 0, 2)!!, digits(time, 3, 5)!!,
        )
    }

    /** The reminder points of one to-do (empty when reminders are off, done, or no `due`). */
    fun reminderPoints(todo: Todo, s: Alerts): List<ReminderPoint> {
        if (!s.todoReminders || todo.done) return emptyList()
        return schedulePoints(todo, s)
    }

    /**
     * Points of a to-do regardless of `done` and the reminders switch. Used to keep fired keys
     * alive (pruning) so un-ticking or re-enabling never re-fires.
     */
    private fun schedulePoints(todo: Todo, s: Alerts): List<ReminderPoint> {
        val due = todo.due ?: return emptyList()
        val dueTime = todo.dueTime
        fun key(kind: ReminderKind) = "${todo.id}|$due|${dueTime ?: ""}|${kind.key}"
        if (dueTime != null) {
            val dueAt = parseLocal("${due}T$dueTime") ?: return emptyList()
            return listOf(
                ReminderPoint(key(ReminderKind.Lead), ReminderKind.Lead, dueAt - s.leadMinutes, dueAt + GRACE_MINUTES),
            )
        }
        val midnight = parseLocal("${due}T00:00") ?: return emptyList()
        val dayTime = parseLocal("1970-01-01T${s.dayTime}") ?: return emptyList()
        return listOf(
            ReminderPoint(key(ReminderKind.DayBefore), ReminderKind.DayBefore, midnight - DAY + dayTime, midnight + DAY),
            ReminderPoint(key(ReminderKind.DueDay), ReminderKind.DueDay, midnight + dayTime, midnight + DAY),
        )
    }

    /** Clips to [max] code points, ending in `…` when cut (counts code points like Rust `chars()`). */
    private fun clip(s: String, max: Int): String {
        if (s.codePointCount(0, s.length) <= max) return s
        return s.substring(0, s.offsetByCodePoints(0, max - 1)) + "…"
    }

    private fun noteLine(note: String): String = clip(note.split('\n').first().trimEnd('\r').trim(), MAX_NOTE)

    private fun hhmm(minute: Long): String {
        val m = Math.floorMod(minute, DAY)
        return String.format(Locale.ROOT, "%02d:%02d", m / 60, m % 60)
    }

    private fun leadTitle(t: String, remaining: Long): String = when {
        remaining <= 0 -> "Due now: $t"
        remaining < 60 -> "Due in $remaining min: $t"
        remaining % 60 == 0L -> "Due in ${remaining / 60} h: $t"
        else -> "Due in ${remaining / 60} h ${remaining % 60} min: $t"
    }

    internal fun leadBody(dueAt: Long, now: Long, note: String): String {
        val body = if (dueAt <= now) {
            "Was due at ${hhmm(dueAt)}"
        } else {
            val day = when (Math.floorDiv(dueAt, DAY) - Math.floorDiv(now, DAY)) {
                0L -> "Today"
                1L -> "Tomorrow"
                else -> {
                    val c = civilFromDays(Math.floorDiv(dueAt, DAY))
                    String.format(Locale.ROOT, "%02d/%02d", c[2], c[1])
                }
            }
            "$day at ${hhmm(dueAt)}"
        }
        return if (note.isEmpty()) body else "$body · $note"
    }

    /** Reminders to show at [now]: per to-do at most one, the latest pending point; ordered by `order`. */
    fun dueFirings(todos: List<Todo>, s: Alerts, fired: Set<String>, now: Long): List<Firing> {
        val out = ArrayList<Firing>()
        for (todo in todos.sortedBy { it.order }) {
            val points = reminderPoints(todo, s)
            val p = points
                .filter { it.at <= now && now < it.deadline && it.key !in fired }
                .maxByOrNull { it.at } ?: continue
            val t = clip(todo.title.trim(), MAX_TITLE)
            val note = noteLine(todo.note)
            val (title, body) = when (p.kind) {
                ReminderKind.Lead -> {
                    val dueAt = p.deadline - GRACE_MINUTES
                    leadTitle(t, dueAt - now) to leadBody(dueAt, now, note)
                }
                ReminderKind.DayBefore -> "Due tomorrow: $t" to note
                ReminderKind.DueDay -> "Due today: $t" to note
            }
            out.add(Firing(todo.id, p.kind, title, body, points.filter { it.at <= now }.map { it.key }))
        }
        return out
    }

    /** Earliest not-yet-fired point after [now] (when to wake up next). */
    fun nextPoint(todos: List<Todo>, s: Alerts, fired: Set<String>, now: Long): Long? =
        todos.flatMap { reminderPoints(it, s) }
            .filter { it.at > now && now < it.deadline && it.key !in fired }
            .minOfOrNull { it.at }

    /**
     * Drops keys whose to-do is gone or whose deadline has passed. Keys of done to-dos (or with
     * reminders off) stay until their deadline: un-ticking or re-enabling must not re-fire.
     */
    fun pruneFired(fired: Set<String>, todos: List<Todo>, s: Alerts, now: Long): Set<String> =
        todos.flatMap { schedulePoints(it, s) }
            .filter { now < it.deadline && it.key in fired }
            .mapTo(HashSet()) { it.key }

    fun batteryTextPhone(pct: Int): Pair<String, String> =
        "Battery low: $pct%" to "Plug in your phone to keep the deck running."
}
