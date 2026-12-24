package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import io.github.rickymta.deckstudio.panel.ChartSource
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.Trace
import io.github.rickymta.deckstudio.panel.WidgetText
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.panel.string
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashTheme
import kotlin.math.max
import kotlin.math.min

/** The last hour of the CPU, the GPU or the network, with the hardware's name and its current values. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class ChartWidget(context: Context, def: WidgetDef, data: PanelData) : WidgetView(context, def, data) {
    override val kinds = setOf(PanelData.Kind.STATS)

    private val source = ChartSource.of(def.options.string("source"))

    private var reading: ChartSource.Reading? = null
    private var trace: Trace? = null
    private var version = -1

    /** A current value: at [x], centred on [cy], in pixels. */
    private class Value(val parts: List<WidgetText.Part>, val x: Float, val cy: Float)

    // Set in arrange(): sizes for text(), the rest in pixels.
    private var name = ""
    private var nameSize = 0f
    private var nameRight = 0f
    private var chipSize = 0f
    private var chipL = 0f
    private var values: List<Value> = emptyList()
    private var valueSize = 0f
    private var arrowSize = 0f

    /** Room before each value for its arrow; 0 when there is only one value. */
    private var arrowRoom = 0f

    override fun refresh(): Boolean {
        val next = source.read(data.stats)
        val newHistory = data.buffer.version != version
        if (next == reading && !newHistory) return false
        reading = next
        if (newHistory) {
            version = data.buffer.version
            trace = Trace.of(data.buffer.within(SPAN_MS), SPAN_MS, source.picks)
        }
        return true
    }

    override fun arrange() {
        val r = reading ?: return
        val short = min(width, height)
        val gap = width * 0.025f
        chipSize = size(clampDp(short * 0.056f, 8f, 12f))
        nameSize = size(clampDp(short * 0.058f, 8f, 13f))
        val right = width - pad
        chipL = if (r.chip.isEmpty()) right else right - measure(r.chip, chipSize) - 2 * CHIP_PAD_X * u(chipSize)
        nameRight = if (r.chip.isEmpty()) right else chipL - gap
        name = fit(r.name, nameSize, nameRight - pad - labelWidth(fitLabel(source.label)) - gap)
        arrangeValues(r.values.map(WidgetText::valueParts), belowLabel + max(0f, chipH() - labelLine) / 2 + height * 0.02f)
    }

    /** From left to right; one that does not fit goes on the next line. */
    private fun arrangeValues(parts: List<List<WidgetText.Part>>, top: Float) {
        val single = parts.size == 1
        valueSize = if (single) min(height * 0.23f, width * 0.16f) else min(height * 0.17f, width * 0.09f)
        arrowSize = size(min(height * 0.13f, width * 0.07f))
        arrowRoom = if (single) 0f else measure("↓", arrowSize) + width * 0.01f
        var x = pad
        var cy = top + valueSize / 2
        values = parts.map {
            val w = arrowRoom + valueWidth(it, valueSize)
            if (x > pad && x + w > width - pad) {
                x = pad
                cy += valueSize + height * 0.01f
            }
            Value(it, x, cy).also { x += w + width * 0.04f }
        }
    }

    private fun chipH() = if (reading?.chip.isNullOrEmpty()) 0f else u(chipSize) * CHIP_LINE

    override fun onDraw(canvas: Canvas) {
        drawCard(canvas)
        val r = reading ?: return
        drawChart(canvas)
        label(canvas, source.label, source.colors[0])
        val cy = pad + labelLine / 2
        text(canvas, name, nameRight - measure(name, nameSize), baseline(cy, nameSize), nameSize, DashTheme.MUTED)
        if (r.chip.isNotEmpty()) {
            val half = chipH() / 2
            outline(canvas, chipL, cy - half, width - pad, cy + half, DashTheme.LINE, size(half), size(density), fill = CHIP_FILL)
            text(canvas, r.chip, chipL + CHIP_PAD_X * u(chipSize), baseline(cy, chipSize), chipSize, DashTheme.TEXT)
        }
        for (i in values.indices) {
            val v = values[i]
            if (arrowRoom > 0f) text(canvas, if (i == 0) "↓" else "↑", v.x, baseline(v.cy, arrowSize), arrowSize, source.colors[i])
            val x = v.x + arrowRoom
            bigValue(canvas, v.parts, x, v.cy, valueSize, width - pad - x)
        }
    }

    /** The lower two thirds of the card, up to its edges. */
    private fun drawChart(c: Canvas) {
        val top = height / 3f
        val bottom = height.toFloat()
        val right = width.toFloat()
        c.save()
        clipCard(c)
        for (i in 1..3) divider(c, 0f, top + (bottom - top) * i / 4, width = right)
        val t = trace
        if (t != null) {
            val hi = source.max ?: t.max
            for (i in t.series.indices) {
                spark(c, t.series[i], 0f, top + density, right, bottom - density, source.colors[i], 0f, hi, i == 0, size(2 * density), t.xs)
            }
        }
        c.restore()
    }

    private companion object {
        const val SPAN_MS = 60 * 60_000L

        // The chip, against the size of its text.
        const val CHIP_PAD_X = 0.7f
        const val CHIP_LINE = 1.65f

        /** The page background at 60 %. */
        const val CHIP_FILL = 0x9907080C.toInt()
    }
}
