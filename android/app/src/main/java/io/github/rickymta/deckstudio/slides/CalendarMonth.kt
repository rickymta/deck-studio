package io.github.rickymta.deckstudio.slides

import java.util.Calendar
import java.util.Locale

/** Pure month-grid maths for the agenda slide: always 6 rows x 7 columns. */
object CalendarMonth {
    data class Cell(val day: Int, val inMonth: Boolean, val weekend: Boolean, val isToday: Boolean, val hasTodo: Boolean)

    /** [firstDayOfWeek] is a Calendar.MONDAY-style constant; [dueDates] are "YYYY-MM-DD" of open to-dos. */
    fun build(year: Int, month0: Int, firstDayOfWeek: Int, today: Calendar, dueDates: Set<String>): List<List<Cell>> {
        val cal = Calendar.getInstance().apply {
            clear()
            set(year, month0, 1)
        }
        val lead = ((cal.get(Calendar.DAY_OF_WEEK) - firstDayOfWeek) % 7 + 7) % 7
        cal.add(Calendar.DAY_OF_MONTH, -lead)
        val ty = today.get(Calendar.YEAR)
        val tm = today.get(Calendar.MONTH)
        val td = today.get(Calendar.DAY_OF_MONTH)
        return List(6) {
            List(7) {
                val y = cal.get(Calendar.YEAR)
                val m = cal.get(Calendar.MONTH)
                val d = cal.get(Calendar.DAY_OF_MONTH)
                val dow = cal.get(Calendar.DAY_OF_WEEK)
                val cell = Cell(
                    day = d,
                    inMonth = y == year && m == month0,
                    weekend = dow == Calendar.SATURDAY || dow == Calendar.SUNDAY,
                    isToday = y == ty && m == tm && d == td,
                    hasTodo = dueDates.isNotEmpty() && key(y, m, d) in dueDates,
                )
                cal.add(Calendar.DAY_OF_MONTH, 1)
                cell
            }
        }
    }

    fun key(y: Int, m0: Int, d: Int): String = String.format(Locale.ROOT, "%04d-%02d-%02d", y, m0 + 1, d)
}
