package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import io.github.rickymta.deckstudio.panel.MetricSource
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.Trace
import io.github.rickymta.deckstudio.panel.WidgetText
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.panel.flag
import io.github.rickymta.deckstudio.panel.string
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashTheme
import kotlin.math.min

/** One reading of the computer as a big number, over its last ten minutes. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class MetricWidget(context: Context, def: WidgetDef, data: PanelData) : WidgetView(context, def, data) {
    override val kinds = setOf(PanelData.Kind.STATS)

    private val source = MetricSource.of(def.options.string("source"))
    private val withChart = def.options.flag("chart", true)

    /** One row high: the second line moves up next to the label. */
    private val low = def.h < 2

    private var reading: MetricSource.Reading? = null
    private var trace: Trace? = null
    private var version = -1

    // Set in arrange(): sizes for text(), the rest in pixels.
    private var value: List<WidgetText.Part> = emptyList()
    private var valueSize = 0f
    private var subSize = 0f
    private var sub = ""

    override fun refresh(): Boolean {
        val next = source.read(data.stats)
        val newHistory = withChart && data.buffer.version != version
        if (next == reading && !newHistory) return false
        reading = next
        if (newHistory) {
            version = data.buffer.version
            trace = Trace.of(data.buffer.within(SPAN_MS), SPAN_MS, listOf(source.pick))
        }
        return true
    }

    override fun arrange() {
        val r = reading ?: return
        value = WidgetText.valueParts(r.value)
        valueSize = min(height * 0.33f, width * 0.21f)
        val short = min(width, height)
        val room = width - 2 * pad
        if (low) {
            subSize = size(clampDp(short * 0.13f, 8f, 12f))
            sub = fit(r.sub, subSize, room - labelWidth(fitLabel(source.label)) - width * 0.03f)
        } else {
            subSize = size(clampDp(short * 0.08f, 9f, 16f))
            sub = fit(r.sub, subSize, room)
        }
    }

    override fun onDraw(canvas: Canvas) {
        drawCard(canvas)
        val r = reading ?: return
        trace?.let { drawTrace(canvas, it) }
        label(canvas, source.label, source.color)
        val top = belowLabel + height * 0.05f
        bigValue(canvas, value, pad, top + valueSize / 2, valueSize, width - 2 * pad, r.color)
        if (low) {
            text(canvas, sub, width - pad - measure(sub, subSize), baseline(pad + labelLine / 2, subSize), subSize, DashTheme.MUTED)
        } else {
            val y = top + valueSize + height * 0.035f + u(subSize) * LINE / 2
            text(canvas, sub, pad, baseline(y, subSize), subSize, DashTheme.MUTED)
        }
    }

    private fun drawTrace(c: Canvas, t: Trace) {
        c.save()
        clipCard(c)
        val chartTop = height * (if (low) 0.72f else 0.68f)
        val color = if (low) (source.color and 0xFFFFFF) or LOW_ALPHA else source.color
        spark(c, t.series[0], 0f, chartTop + density, width.toFloat(), height - density, color, 0f, source.max ?: t.max, true, size(2 * density), t.xs)
        c.restore()
    }

    private companion object {
        const val SPAN_MS = 10 * 60_000L

        /** The line runs behind the number of a low tile, so it is fainter there: 60 %. */
        const val LOW_ALPHA = 0x99000000.toInt()
    }
}
