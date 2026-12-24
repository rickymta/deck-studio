package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.WeatherModel
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.panel.flag
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashTheme
import io.github.rickymta.deckstudio.slides.WeatherIcons
import java.util.Locale
import kotlin.math.min

/** The weather now: one line straight on the page while low, a card with the coming days from 3 rows up. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class WeatherWidget(context: Context, def: WidgetDef, data: PanelData) : WidgetView(context, def, data) {
    override val kinds = setOf(PanelData.Kind.WEATHER, PanelData.Kind.CLOCK) // the clock only for its age

    private val forecast = def.options.flag("forecast", true)
    private val low = def.h < 3
    private var model: WeatherModel? = null

    // Set in arrange(): sizes for text(), the rest in pixels.
    private var icon = 0f
    private var tempSize = 0f
    private var infoSize = 0f
    private var daySize = 0f
    private var gap = 0f
    private var infoX = 0f
    private var place = ""

    /** Next to the temperature, from the top; the first is the condition. */
    private var info: List<String> = emptyList()

    override fun refresh(): Boolean {
        val next = data.weather?.let { WeatherModel.of(it, forecast, System.currentTimeMillis(), Locale.getDefault()) }
        if (next == model) return false
        model = next
        return true
    }

    override fun arrange() {
        val m = model ?: return
        val w = width.toFloat()
        val h = height.toFloat()
        val left: Float
        if (low) {
            left = barePad
            gap = w * 0.025f
            icon = min(h * 0.68f, w * 0.22f)
            tempSize = size(min(h * 0.56f, w * 0.17f))
            infoSize = size(clampDp(min(h * 0.2f, w * 0.055f), 9f, 17f))
        } else {
            left = pad
            gap = w * 0.04f
            icon = min(h * 0.34f, w * 0.24f)
            tempSize = size(min(h * 0.28f, w * 0.19f))
            infoSize = size(clampDp(min(h * 0.07f, w * 0.05f), 9f, 17f))
            daySize = size(clampDp(min(h * 0.05f, w * 0.042f), 8f, 14f))
        }
        infoX = left + icon + gap + measure(m.temp, tempSize, light = true) + gap + if (low) w * 0.01f else 0f
        val room = w - left - infoX
        info = (if (low) listOf(m.condition, m.placeLine) else listOf(m.condition, m.range, m.wind)).map { fit(it, infoSize, room) }
        place = fitLabel(m.place)
    }

    override fun onDraw(canvas: Canvas) {
        val m = model
        if (m == null) {
            drawCard(canvas)
            label(canvas, "Weather", DashTheme.CPU)
            empty(canvas, "No weather yet")
            return
        }
        if (low) {
            drawNow(canvas, m, barePad, height / 2f)
            return
        }
        drawCard(canvas)
        label(canvas, place, DashTheme.CPU)
        val daysTop = if (m.days.isEmpty()) height - pad else drawDays(canvas, m.days)
        drawNow(canvas, m, pad, (belowLabel + daysTop) / 2)
    }

    private fun drawNow(c: Canvas, m: WeatherModel, left: Float, cy: Float) {
        weatherIcon(c, WeatherIcons.forCode(m.code), m.isDay, left, cy - icon / 2, left + icon, cy + icon / 2)
        text(c, m.temp, left + icon + gap, baseline(cy, tempSize), tempSize, DashTheme.TEXT, light = true)
        val line = u(infoSize) * LINE
        val lines = if (m.age == null) info.size else info.size + 1
        val first = cy - line * (lines - 1) / 2
        for (i in info.indices) {
            val y = first + line * i
            text(c, info[i], infoX, baseline(y, infoSize), infoSize, if (i == 0) DashTheme.TEXT else DashTheme.MUTED)
        }
        if (m.age != null) {
            val size = infoSize * AGE
            text(c, m.age, infoX, baseline(first + line * info.size, size), size, DashTheme.WARN, maxW = width - left - infoX)
        }
    }

    /** The row of days along the bottom, under a line; returns its upper edge. */
    private fun drawDays(c: Canvas, days: List<WeatherModel.Day>): Float {
        val line = u(daySize) * LINE
        val iconH = u(daySize) * 2
        val iconGap = height * 0.01f
        val contentTop = height - pad - 3 * line - iconH - 2 * iconGap
        val top = contentTop - height * 0.04f
        divider(c, pad, top, width = width - 2 * pad)
        val column = (width - 2 * pad) / days.size
        for (i in days.indices) {
            val d = days[i]
            val cx = pad + column * (i + 0.5f)
            val iconTop = contentTop + line + iconGap
            val maxTop = iconTop + iconH + iconGap
            dayText(c, d.name, cx, contentTop + line / 2, DashTheme.MUTED, column)
            weatherIcon(c, WeatherIcons.forCode(d.code), true, cx - iconH / 2, iconTop, cx + iconH / 2, iconTop + iconH)
            dayText(c, d.max, cx, maxTop + line / 2, DashTheme.TEXT, column)
            dayText(c, d.min, cx, maxTop + line * 1.5f, DashTheme.MUTED, column)
        }
        return top
    }

    private fun dayText(c: Canvas, s: String, cx: Float, cy: Float, color: Int, room: Float) {
        text(c, s, cx, baseline(cy, daySize), daySize, color, align = Paint.Align.CENTER, maxW = room)
    }

    private companion object {
        /** Size of the age against the other lines. */
        const val AGE = 0.8f
    }
}
