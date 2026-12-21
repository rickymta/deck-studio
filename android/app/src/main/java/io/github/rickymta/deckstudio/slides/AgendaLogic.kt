package io.github.rickymta.deckstudio.slides

import io.github.rickymta.deckstudio.protocol.Todo
import java.util.Locale

/** Pure rules of the agenda slide (kept out of the View so they can be unit-tested). */
object AgendaLogic {
    private const val HOUR_MS = 3_600_000L

    /** Open items first, then by the agent's `order`. */
    fun sorted(todos: List<Todo>): List<Todo> = todos.sortedWith(compareBy<Todo> { it.done }.thenBy { it.order })

    /** Copy of [todos] with [id] set to [done]; other items are the same instances. */
    fun toggled(todos: List<Todo>, id: String, done: Boolean): List<Todo> =
        todos.map { if (it.id == id && it.done != done) it.copy(done = done) else it }

    /** Dates of the not-yet-done to-dos. */
    fun dueDates(todos: List<Todo>): Set<String> = todos.filter { !it.done && it.due != null }.mapTo(HashSet()) { it.due!! }

    /** "updated N h ago" once the weather is older than 3 h, else null. */
    fun updatedAgo(updatedAt: Long, now: Long): String? {
        val age = now - updatedAt
        if (age <= 3 * HOUR_MS) return null
        return "updated ${age / HOUR_MS} h ago"
    }

    /** "Due 23/12" from "2026-12-23", plus " 14:30" when [dueTime] is given; null for null or malformed [due]. */
    fun dueLabel(due: String?, dueTime: String? = null): String? {
        if (due == null || due.length != 10 || due[4] != '-' || due[7] != '-') return null
        val m = due.substring(5, 7).toIntOrNull() ?: return null
        val d = due.substring(8, 10).toIntOrNull() ?: return null
        val day = String.format(Locale.ROOT, "Due %02d/%02d", d, m)
        return if (dueTime == null) day else "$day $dueTime"
    }

    /** java.util.Calendar.DAY_OF_WEEK (1 = Sunday) of "YYYY-MM-DD", or null when malformed. */
    fun dayOfWeek(date: String): Int? {
        if (date.length != 10 || date[4] != '-' || date[7] != '-') return null
        val y = date.substring(0, 4).toIntOrNull() ?: return null
        val m = date.substring(5, 7).toIntOrNull() ?: return null
        val d = date.substring(8, 10).toIntOrNull() ?: return null
        if (m !in 1..12 || d !in 1..31) return null
        return java.util.Calendar.getInstance().apply { clear(); set(y, m - 1, d) }.get(java.util.Calendar.DAY_OF_WEEK)
    }
}
