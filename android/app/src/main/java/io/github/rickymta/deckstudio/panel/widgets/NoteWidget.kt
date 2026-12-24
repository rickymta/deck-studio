package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Shader
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.panel.string
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashTheme
import kotlin.math.min

/** A text written on the computer; what does not fit fades out at the bottom. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class NoteWidget(context: Context, def: WidgetDef, data: PanelData) : WidgetView(context, def, data) {
    private val title = def.options.string("title").ifEmpty { "Note" }
    private val note = def.options.string("text")

    private val textPaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply { color = DashTheme.TEXT }
    private val fadePaint = Paint()

    // Set in arrange().
    private var titleFit = ""
    private var lines: StaticLayout? = null
    private var top = 0f
    private var bottom = 0f
    private var fadeTop = 0f

    @Suppress("DEPRECATION") // StaticLayout.Builder needs API 23
    override fun arrange() {
        titleFit = fitLabel(title)
        top = belowLabel + height * 0.04f
        bottom = height - pad
        val em = clampDp(min(width, height) * 0.085f, 9f, 16f)
        textPaint.textSize = em
        val spacing = em * LINE_HEIGHT / textPaint.getFontMetrics(null)
        val room = (width - 2 * pad).toInt().coerceAtLeast(1)
        lines = StaticLayout(note, textPaint, room, Layout.Alignment.ALIGN_NORMAL, spacing, 0f, false)
        fadeTop = (bottom - 2 * em).coerceAtLeast(top)
        fadePaint.shader = LinearGradient(0f, fadeTop, 0f, bottom, DashTheme.CARD and 0xFFFFFF, DashTheme.CARD, Shader.TileMode.CLAMP)
    }

    override fun onDraw(canvas: Canvas) {
        drawCard(canvas)
        label(canvas, titleFit, DashTheme.CPU)
        val text = lines ?: return
        canvas.save()
        canvas.clipRect(pad, top, width - pad, bottom)
        canvas.translate(pad, top)
        text.draw(canvas)
        canvas.restore()
        if (text.height > bottom - top) canvas.drawRect(pad, fadeTop, width - pad, bottom, fadePaint)
    }

    private companion object {
        const val LINE_HEIGHT = 1.375f
    }
}
