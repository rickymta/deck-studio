package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.TimeText
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.panel.zones
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashTheme
import io.github.rickymta.deckstudio.slides.Format
import kotlin.math.min

/** The time in up to four zones, side by side. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class WorldClockWidget(context: Context, def: WidgetDef, data: PanelData) : WidgetView(context, def, data) {
    override val kinds = setOf(PanelData.Kind.CLOCK)

    private val zones = def.options.zones()
    private var times: List<String> = emptyList()

    // Set in arrange().
    private var names: List<String> = emptyList()
    private var nameSize = 0f
    private var timeSize = 0f

    override fun refresh(): Boolean {
        val now = System.currentTimeMillis()
        val next = zones.map { TimeText.zoneTime(it.tz, now, false) ?: Format.DASH }
        if (next == times) return false
        times = next
        return true
    }

    private fun columnWidth() = (width - 2 * pad) / zones.size

    /** Space for text in a column. */
    private fun columnRoom() = columnWidth() - width * 0.02f

    override fun arrange() {
        if (zones.isEmpty()) return
        nameSize = size(clampDp(min(width, height) * 0.07f, 7f, 13f))
        timeSize = size(min(height * 0.34f, width * 0.34f / zones.size))
        names = zones.map { fit(it.label.uppercase(), nameSize, columnRoom(), bold = true) }
    }

    override fun onDraw(canvas: Canvas) {
        drawCard(canvas)
        if (zones.isEmpty()) {
            label(canvas, "World clocks", DashTheme.CPU)
            empty(canvas, "No time zones")
            return
        }
        val nameH = u(nameSize) * LINE
        val gap = height * 0.04f
        val top = (height - nameH - gap - u(timeSize)) / 2
        val column = columnWidth()
        val room = columnRoom()
        for (i in names.indices) {
            val cx = pad + column * (i + 0.5f)
            text(canvas, names[i], cx, baseline(top + nameH / 2, nameSize), nameSize, DashTheme.MUTED, bold = true, align = Paint.Align.CENTER, maxW = room)
            text(canvas, times[i], cx, baseline(top + nameH + gap + u(timeSize) / 2, timeSize), timeSize, DashTheme.TEXT, light = true, align = Paint.Align.CENTER, maxW = room)
            if (i > 0) divider(canvas, pad + column * i, top, height = height - 2 * top)
        }
    }
}
