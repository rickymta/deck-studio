package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.view.MotionEvent
import io.github.rickymta.deckstudio.net.LinkState
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.WidgetFactory
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashTheme
import io.github.rickymta.deckstudio.speaker.SpeakerStatus
import kotlin.math.min

/** Turns this phone into the computer's speaker: a tap anywhere switches it on and off. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class SpeakerWidget(
    context: Context,
    def: WidgetDef,
    data: PanelData,
    private val actions: WidgetFactory.Actions,
) : WidgetView(context, def, data) {
    override val kinds = setOf(PanelData.Kind.SPEAKER)

    private val small = def.h < 2
    private var shown: SpeakerStatus = SpeakerStatus.OFF
    private var available = true
    private var down = false

    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val wave = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 2f
        strokeCap = Paint.Cap.ROUND
    }

    // Set in arrange().
    private var radius = 0f
    private var cx = 0f
    private var cy = 0f
    private var textX = 0f
    private var titleSize = 0f
    private var titleY = 0f
    private var textSize = 0f
    private var textY = 0f
    private var status = ""

    override fun refresh(): Boolean {
        if (data.speaker == shown && data.speakerAvailable == available) return false
        shown = data.speaker
        available = data.speakerAvailable
        return true
    }

    override fun arrange() {
        val w = width.toFloat()
        val h = height.toFloat()
        val edge = if (small) barePad else pad
        val top = if (small) 0f else belowLabel
        val bottom = if (small) h else h - pad
        cy = (top + bottom) / 2
        radius = min((bottom - top) * (if (small) 0.4f else 0.46f), w * 0.15f)
        cx = edge + radius
        textX = cx + radius + w * 0.05f
        val room = w - edge - textX
        titleSize = size(clampDp(min(h * 0.2f, w * 0.09f), 12f, 30f))
        textSize = size(clampDp(min(h * 0.12f, w * 0.052f), 9f, 17f))
        val titleH = u(titleSize) * LINE
        val textH = u(textSize) * LINE
        titleY = cy - textH / 2
        textY = cy + titleH / 2
        status = fit(if (off()) "Turned off on the computer" else shown.text, textSize, room)
    }

    /** Nothing to turn on; what still plays can be stopped. */
    private fun off() = !available && shown.state == LinkState.OFF

    override fun onDraw(canvas: Canvas) {
        if (!small) {
            drawCard(canvas)
            label(canvas, "Speaker", DashTheme.MEDIA)
        }
        val on = shown.state != LinkState.OFF
        val playing = shown.state == LinkState.ON
        dot(canvas, cx, cy, radius, if (on) DashTheme.MEDIA else DashTheme.LINE)
        drawIcon(canvas, if (on) DashTheme.BG else DashTheme.TEXT, waves = playing || !on)
        text(canvas, if (on) "On" else "Off", textX, baseline(titleY, titleSize), titleSize, DashTheme.TEXT, bold = true)
        val warn = !on && shown.problem != null && !off()
        text(canvas, status, textX, baseline(textY, textSize), textSize, if (warn) DashTheme.WARN else DashTheme.MUTED)
    }

    private fun drawIcon(c: Canvas, color: Int, waves: Boolean) {
        val side = radius * 1.1f
        c.save()
        c.translate(cx - side / 2, cy - side / 2)
        c.scale(side / 24, side / 24)
        fill.color = color
        c.drawPath(CONE, fill)
        if (waves) {
            wave.color = color
            c.drawArc(NEAR, -45f, 90f, false, wave)
            c.drawArc(FAR, -45f, 90f, false, wave)
        }
        c.restore()
    }

    /** Always takes the touch; a page swipe takes it away again with ACTION_CANCEL. */
    @SuppressLint("ClickableViewAccessibility") // performClick is called; nothing else listens
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> down = true
            MotionEvent.ACTION_POINTER_DOWN, MotionEvent.ACTION_CANCEL -> down = false
            MotionEvent.ACTION_UP -> {
                val inside = event.x >= 0 && event.x < width && event.y >= 0 && event.y < height
                if (down && inside && !off()) actions.toggleSpeaker()
                down = false
            }
        }
        return true
    }

    private companion object {
        // In a 24 x 24 box, the same as in the desktop preview.
        val CONE = Path().apply {
            moveTo(3f, 9f)
            lineTo(7f, 9f)
            lineTo(12f, 4.5f)
            lineTo(12f, 19.5f)
            lineTo(7f, 15f)
            lineTo(3f, 15f)
            close()
        }
        val NEAR = RectF(8f, 8f, 16f, 16f)
        val FAR = RectF(4.5f, 4.5f, 19.5f, 19.5f)
    }
}
