package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.WidgetText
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
        drawBattery(canvas, left, cy, glyph / GLYPH_W)

        val x = left + glyph + width * 0.05f
        val size = size(min(height * 0.5f, width * 0.22f))
        val y = baseline(cy, size)
        val w = text(canvas, number, x, y, size, DashTheme.TEXT, light = true)
        if (shown != null) text(canvas, "%", x + w + u(size) * 0.05f, y, size * 0.5f, DashTheme.MUTED, light = true)
    }

    /** Drawn in a 46 x 24 box, [k] pixels per unit. */
    private fun drawBattery(c: Canvas, left: Float, cy: Float, k: Float) {
        c.save()
        c.translate(left, cy - 12 * k)
        c.scale(k, k)
        val unit = size(1f) // the canvas is scaled: one unit of the box
        outline(c, 1f, 1f, 40f, 23f, DashTheme.MUTED, 6 * unit, 1.6f * unit)
        seg(c, 43f, 9f, 43f, 15f, DashTheme.MUTED, 3 * unit)
        val pct = shown?.first ?: 0
        val charging = shown?.second == true
        if (pct > 0) {
            val color = if (WidgetText.batteryLow(pct, charging)) DashTheme.TEMP_HOT else DashTheme.CPU
            card(c, 4f, 4f, 4f + 0.33f * pct, 20f, color, 3 * unit, border = false)
        }
        if (charging) {
            bolt.style = Paint.Style.FILL
            bolt.color = DashTheme.TEXT
            c.drawPath(boltShape, bolt)
            bolt.style = Paint.Style.STROKE
            bolt.color = DashTheme.BG
            c.drawPath(boltShape, bolt)
        }
        c.restore()
    }

    private val bolt = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        strokeWidth = 1.4f
        strokeJoin = Paint.Join.ROUND
    }
    private val boltShape = Path().apply {
        moveTo(22f, 3.5f)
        lineTo(13.5f, 13f)
        lineTo(19f, 13f)
        lineTo(17.5f, 20.5f)
        lineTo(26f, 11f)
        lineTo(20.5f, 11f)
        close()
    }

    private companion object {
        const val GLYPH_W = 46f
    }
}
