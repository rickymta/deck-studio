package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.TimeText
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.panel.string
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.AgendaLogic
import io.github.rickymta.deckstudio.slides.CalendarMonth
import io.github.rickymta.deckstudio.slides.DashTheme
import java.util.Calendar
import java.util.Locale
import java.util.TimeZone
import kotlin.math.min

/** This month, with today and the days that have open to-dos marked. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class CalendarWidget(context: Context, def: WidgetDef, data: PanelData) : WidgetView(context, def, data) {
    /** The clock only turns the page at midnight; see [refresh]. */
    override val kinds = setOf(PanelData.Kind.CLOCK, PanelData.Kind.TODOS)

    private val firstDay = if (def.options.string("weekStart") == "sun") Calendar.SUNDAY else Calendar.MONDAY
    private val heads = TimeText.weekdayInitials(firstDay, Locale.getDefault())
    private val monthPattern = datePattern("yMMMM")

    private var shownDay = ""
    private var due: Set<String> = emptySet()
    private var month = ""
    private var weeks: List<List<CalendarMonth.Cell>> = emptyList()

    // Set in arrange().
    private var daySize = 0f

    override fun refresh(): Boolean {
        val today = Calendar.getInstance()
        val year = today.get(Calendar.YEAR)
        val month0 = today.get(Calendar.MONTH)
        val day = CalendarMonth.key(year, month0, today.get(Calendar.DAY_OF_MONTH))
        val nextDue = AgendaLogic.dueDates(data.todos)
        if (day == shownDay && nextDue == due) return false
        shownDay = day
        due = nextDue
        month = TimeText.date(today.timeInMillis, monthPattern, TimeZone.getDefault(), Locale.getDefault())
        weeks = CalendarMonth.build(year, month0, firstDay, today, due)
        return true
    }

    override fun arrange() {
        daySize = size(clampDp(min(width, height) * 0.052f, 8f, 17f))
    }

    override fun onDraw(canvas: Canvas) {
        drawCard(canvas)
        label(canvas, month, DashTheme.CPU)
        val top = belowLabel + height * 0.03f
        val column = (width - 2 * pad) / 7
        val row = (height - pad - top) / (weeks.size + 1)
        for (i in heads.indices) {
            val size = daySize * 0.8f
            text(canvas, heads[i], pad + column * (i + 0.5f), baseline(top + row / 2, size), size, DashTheme.MUTED, bold = true, align = Paint.Align.CENTER, maxW = column)
        }
        val em = u(daySize)
        val radius = min(em, min(row, column) / 2)
        for (r in weeks.indices) {
            val week = weeks[r]
            val cy = top + row * (r + 1.5f)
            for (i in week.indices) {
                val cell = week[i]
                val cx = pad + column * (i + 0.5f)
                if (cell.isToday) dot(canvas, cx, cy, radius, DashTheme.CPU)
                val color = when {
                    cell.isToday -> DashTheme.BG
                    cell.inMonth -> DashTheme.TEXT
                    else -> OTHER_MONTH
                }
                text(canvas, DAYS[cell.day], cx, baseline(cy, daySize), daySize, color, bold = cell.isToday, align = Paint.Align.CENTER)
                if (cell.hasTodo) dot(canvas, cx, cy + radius - em * 0.27f, em * 0.13f, if (cell.isToday) DashTheme.BG else DashTheme.NET)
            }
        }
    }

    private companion object {
        val DAYS = Array(32) { it.toString() }

        /** Muted at 40 %. */
        const val OTHER_MONTH = 0x668B93A4
    }
}
