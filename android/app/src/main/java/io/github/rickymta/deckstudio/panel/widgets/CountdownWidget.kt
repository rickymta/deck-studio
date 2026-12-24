package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.TimeText
import io.github.rickymta.deckstudio.panel.WidgetText
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.panel.string
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashTheme
import io.github.rickymta.deckstudio.slides.Format
import java.util.Locale
import java.util.TimeZone
import kotlin.math.min

/** Time left until a moment on the phone's own clock. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class CountdownWidget(context: Context, def: WidgetDef, data: PanelData) : WidgetView(context, def, data) {
    override val kinds = setOf(PanelData.Kind.CLOCK)

    private val title = def.options.string("title").ifEmpty { "Countdown" }
    private val target = def.options.string("target")

    private val datePattern = datePattern("yMMMdHm")

    private var left: String? = null
    private var parts: List<WidgetText.Part> = emptyList()

    /** The moment itself; empty without one, or without room for it. */
    private var moment = ""

    // Set in arrange().
    private var titleFit = ""
    private var momentSize = 0f

    override fun refresh(): Boolean {
        val zone = TimeZone.getDefault()
        val ms = TimeText.parseTarget(target, zone)
        val nextLeft = if (ms == null) Format.DASH else TimeText.countdown(ms, System.currentTimeMillis())
        val nextMoment = if (ms == null || def.h < 2) "" else TimeText.date(ms, datePattern, zone, Locale.getDefault())
        if (nextLeft == left && nextMoment == moment) return false
        left = nextLeft
        parts = WidgetText.valueParts(nextLeft)
        moment = nextMoment
        return true
    }

    override fun arrange() {
        titleFit = fitLabel(title)
        momentSize = size(clampDp(min(width, height) * 0.075f, 9f, 14f))
    }

    override fun onDraw(canvas: Canvas) {
        drawCard(canvas)
        label(canvas, titleFit, DashTheme.CPU)
        val room = width - 2 * pad
        val value = min(height * 0.38f, width * 0.19f)
        val gap = height * 0.05f
        val momentH = u(momentSize) * LINE
        val blockH = value + if (moment.isEmpty()) 0f else gap + momentH
        val top = (belowLabel + height - pad - blockH) / 2
        bigValue(canvas, parts, pad, top + value / 2, value, room)
        if (moment.isNotEmpty()) {
            text(canvas, moment, pad, baseline(top + value + gap + momentH / 2, momentSize), momentSize, DashTheme.MUTED, maxW = room)
        }
    }
}
