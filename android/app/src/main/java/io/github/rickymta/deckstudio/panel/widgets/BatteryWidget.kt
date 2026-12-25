package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashTheme
import io.github.rickymta.deckstudio.slides.Format
import kotlin.math.min

/** The phone's battery; without a card while only one row high. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class BatteryWidget(context: Context, def: WidgetDef, data: PanelData) : WidgetView(context, def, data) {
    override val kinds = setOf(PanelData.Kind.STATUS)

    private val small = def.h < 2
    private var shown: Pair<Int, Boolean>? = null
    private var number = Format.DASH

    override fun refresh(): Boolean {
        val next = data.battery
        if (next == shown) return false
        shown = next
        number = next?.first?.toString() ?: Format.DASH
        return true
    }

    override fun onDraw(canvas: Canvas) {
        val left: Float
        val cy: Float
        if (small) {
            left = barePad
            cy = height / 2f
        } else {
            drawCard(canvas)
            label(canvas, "Phone battery", DashTheme.CPU)
            left = pad
            cy = (belowLabel + height - pad) / 2
        }
        val glyph = min(width * 0.3f, height * 0.76f)
        battery(canvas, left, cy, glyph, shown)

        val x = left + glyph + width * 0.05f
        val size = size(min(height * 0.5f, width * 0.22f))
        val y = baseline(cy, size)
        val w = text(canvas, number, x, y, size, DashTheme.TEXT, light = true)
        if (shown != null) text(canvas, "%", x + w + u(size) * 0.05f, y, size * 0.5f, DashTheme.MUTED, light = true)
    }
}
