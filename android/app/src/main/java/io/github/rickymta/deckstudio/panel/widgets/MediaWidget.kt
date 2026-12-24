package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Shader
import android.os.SystemClock
import android.view.MotionEvent
import io.github.rickymta.deckstudio.panel.MediaModel
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.WidgetFactory
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashTheme
import io.github.rickymta.deckstudio.ui.IconCache
import kotlin.math.max
import kotlin.math.min

/**
 * What the computer is playing: cover, texts, progress and three buttons, which work even when the
 * computer cannot tell what is playing. The cover is beside the rest, or above it in a tall widget.
 */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class MediaWidget(
    context: Context,
    def: WidgetDef,
    data: PanelData,
    private val actions: WidgetFactory.Actions,
    private val icons: IconCache<Bitmap>,
) : WidgetView(context, def, data) {
    override val kinds = setOf(PanelData.Kind.MEDIA, PanelData.Kind.CLOCK) // the clock only for the position

    private val tall = def.h > def.w
    private val align = if (tall) Paint.Align.CENTER else Paint.Align.LEFT
    private val tap = MediaModel.Tap()

    private var model = MediaModel.view(null, 0, 0)

    /** The picture of [coverArt]. */
    private var cover: Bitmap? = null
    private var coverArt: String? = null

    private val coverPaint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
    private val coverRect = RectF()
    private val shape = Paint(Paint.ANTI_ALIAS_FLAG)

    // Set in arrange(): sizes for text(), the rest in pixels.
    private var coverRadius = 0f
    private var left = 0f
    private var room = 0f

    /** Where the texts are aligned to: the left edge of the column or its middle. */
    private var textX = 0f
    private var labelTop = 0f
    private var titleSize = 0f
    private var titleY = 0f
    private var subSize = 0f
    private var subY = 0f
    private var barTop = 0f
    private var barH = 0f
    private var timeSize = 0f
    private var timeY = 0f
    private var button = 0f
    private var buttonsX = 0f
    private var buttonsY = 0f
    private var buttonGap = 0f
    private var label = ""
    private var title = ""
    private var subtitle = ""
    private var position = ""

    override fun refresh(): Boolean {
        val next = MediaModel.view(data.media, data.mediaReceivedAt, SystemClock.elapsedRealtime())
        // A cover on show stays, even when the cache has dropped it meanwhile.
        val picture = if (cover != null && next.art == coverArt) cover else next.art?.let(icons::get)
        if (next == model && picture === cover) return false
        model = next
        cover = picture
        coverArt = next.art
        return true
    }

    override fun arrange() {
        val w = width.toFloat()
        val h = height.toFloat()
        val short = min(w, h)
        val inner = h - 2 * pad
        val m = model

        // Heights of the column, from the top.
        titleSize = size(if (m.nothing) clampDp(min(h * 0.09f, w * 0.05f), 11f, 24f) else clampDp(min(h * 0.11f, w * 0.064f), 12f, 34f))
        subSize = size(clampDp(min(h * 0.07f, w * 0.04f), 9f, 18f))
        val textGap = h * 0.015f
        val titleH = u(titleSize) * LINE
        val subH = if (m.subtitle.isEmpty()) 0f else textGap + u(subSize) * LINE
        val textsH = labelLine + textGap + titleH + subH
        val gap = min(h * 0.045f, 18 * density)
        barH = clampDp(short * 0.016f, 3f, 5f)
        val timeGap = short * 0.015f
        timeSize = size(clampDp(short * 0.046f, 8f, 13f))
        val progressH = if (m.nothing) 0f else barH + timeGap + u(timeSize) + gap
        val above = textsH + progressH + gap
        button = min(min(h * 0.17f, w * 0.13f), min(56 * density, inner - above)).coerceAtLeast(0f)
        val columnH = above + button

        val top = placeCover(w, h, inner, columnH)
        textX = if (tall) left + room / 2 else left
        labelTop = top
        titleY = top + labelLine + textGap + titleH / 2
        subY = titleY + titleH / 2 + textGap + u(subSize) * LINE / 2
        barTop = top + textsH + gap
        timeY = barTop + barH + timeGap + u(timeSize) / 2
        buttonsY = top + columnH - button / 2

        // Further apart than they look in the preview where there is room: a finger has to hit them.
        val sides = button * SIDE
        buttonGap = max(button * 1.23f, min(FINGER_DP * density, (room - sides) / 2))
        buttonsX = if (tall) textX else left + sides / 2 + buttonGap

        label = fitLabel(m.label, room)
        title = fit(m.title, titleSize, room)
        subtitle = fit(m.subtitle, subSize, room)
        position = MediaModel.time(m.positionMs)
    }

    /** Sets the cover's square and the column beside or below it; returns the top of the column. */
    private fun placeCover(w: Float, h: Float, inner: Float, columnH: Float): Float {
        val top: Float
        if (tall) {
            val gap = h * 0.03f
            val side = min(min(w * 0.86f, h * 0.48f), inner - gap - columnH).coerceAtLeast(0f)
            top = pad + side + gap + max(0f, inner - side - gap - columnH) / 2
            coverRect.set((w - side) / 2, pad, (w + side) / 2, pad + side)
            left = pad
        } else {
            val side = min(inner, w * 0.4f)
            top = pad + max(0f, inner - columnH) / 2
            coverRect.set(pad, (h - side) / 2, pad + side, (h + side) / 2)
            left = pad + side + w * 0.04f
        }
        room = w - pad - left
        coverRadius = min(min(w, h) * 0.07f, 16 * density)
        coverPaint.shader = cover?.let(::coverShader)
        return top
    }

    /** The middle square of [b], scaled to [coverRect]. */
    private fun coverShader(b: Bitmap): Shader {
        val scale = coverRect.width() / min(b.width, b.height)
        val matrix = Matrix().apply {
            setScale(scale, scale)
            postTranslate(coverRect.centerX() - b.width * scale / 2, coverRect.centerY() - b.height * scale / 2)
        }
        return BitmapShader(b, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP).apply { setLocalMatrix(matrix) }
    }

    override fun onDraw(canvas: Canvas) {
        drawCard(canvas)
        drawCover(canvas)
        val m = model
        labelAt(canvas, label, DashTheme.MEDIA, textX, labelTop, align)
        text(canvas, title, textX, baseline(titleY, titleSize), titleSize, if (m.nothing) DashTheme.MUTED else DashTheme.TEXT, align = align)
        if (!m.nothing) {
            text(canvas, subtitle, textX, baseline(subY, subSize), subSize, DashTheme.MUTED, align = align)
            bar(canvas, left, barTop, left + room, barTop + barH, m.progress, DashTheme.MEDIA)
            val y = baseline(timeY, timeSize)
            text(canvas, position, left, y, timeSize, DashTheme.MUTED)
            text(canvas, m.durationText, left + room, y, timeSize, DashTheme.MUTED, align = Paint.Align.RIGHT)
        }
        val side = button * SIDE
        drawButton(canvas, PREV, buttonsX - buttonGap, side, main = false)
        drawButton(canvas, if (m.playing) PAUSE else PLAY, buttonsX, button, main = true)
        drawButton(canvas, NEXT, buttonsX + buttonGap, side, main = false)
    }

    private fun drawCover(c: Canvas) {
        if (coverPaint.shader != null) {
            c.drawRoundRect(coverRect, coverRadius, coverRadius, coverPaint)
            return
        }
        shape.color = COVER_FILL
        c.drawRoundRect(coverRect, coverRadius, coverRadius, shape)
        val side = coverRect.width() * 0.4f
        glyph(c, NOTE, coverRect.centerX(), coverRect.centerY(), side, DashTheme.MEDIA)
    }

    private fun drawButton(c: Canvas, icon: Path, cx: Float, diameter: Float, main: Boolean) {
        if (main) {
            dot(c, cx, buttonsY, diameter / 2, DashTheme.MEDIA)
        } else {
            val r = diameter / 2
            outline(c, cx - r, buttonsY - r, cx + r, buttonsY + r, DashTheme.LINE, size(r), size(density), fill = SIDE_FILL)
        }
        glyph(c, icon, cx, buttonsY, diameter * 0.52f, if (main) DashTheme.BG else DashTheme.TEXT)
    }

    /** [icon], drawn in a 24 x 24 box, as a square of [side] around the point. */
    private fun glyph(c: Canvas, icon: Path, cx: Float, cy: Float, side: Float, color: Int) {
        c.save()
        c.translate(cx - side / 2, cy - side / 2)
        c.scale(side / 24, side / 24)
        shape.color = color
        c.drawPath(icon, shape)
        c.restore()
    }

    private fun hit(e: MotionEvent) = MediaModel.hit(e.x, e.y, buttonsX, buttonsY, buttonGap, max(button, buttonGap) / 2)

    /** Always takes the touch; a page swipe takes it away again with ACTION_CANCEL. */
    @SuppressLint("ClickableViewAccessibility") // drawn buttons, there is no child to click
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> tap.down(hit(event))
            MotionEvent.ACTION_POINTER_DOWN, MotionEvent.ACTION_CANCEL -> tap.abandon()
            MotionEvent.ACTION_UP -> tap.up(hit(event))?.let(actions::mediaCmd)
        }
        return true
    }

    private companion object {
        /** Diameter of the outer buttons against the middle one. */
        const val SIDE = 0.76f

        /** Distance between the buttons that a finger hits well. */
        const val FINGER_DP = 48f

        const val COVER_FILL = 0x26E879F9 // DashTheme.MEDIA at 15 %
        const val SIDE_FILL = 0x0DFFFFFF

        // Icons in a 24 x 24 box, the same as in the desktop preview.
        val PREV = Path().apply {
            polygon(17f, 6f, 17f, 18f, 8f, 12f)
            addRect(6f, 6f, 8f, 18f, Path.Direction.CW)
        }
        val NEXT = Path().apply {
            polygon(7f, 6f, 7f, 18f, 16f, 12f)
            addRect(16f, 6f, 18f, 18f, Path.Direction.CW)
        }
        val PLAY = Path().apply { polygon(8f, 5f, 8f, 19f, 19f, 12f) }
        val PAUSE = Path().apply {
            addRect(7f, 5f, 10.5f, 19f, Path.Direction.CW)
            addRect(13.5f, 5f, 17f, 19f, Path.Direction.CW)
        }

        /** Two heads, two stems and the beam between them. */
        val NOTE = Path().apply {
            addCircle(6.5f, 17.5f, 2.5f, Path.Direction.CW)
            addCircle(16.5f, 15.5f, 2.5f, Path.Direction.CW)
            addRect(7.6f, 6f, 9f, 17.5f, Path.Direction.CW)
            addRect(17.6f, 4f, 19f, 15.5f, Path.Direction.CW)
            polygon(7.6f, 5.6f, 19f, 3.1f, 19f, 5.2f, 7.6f, 7.7f)
        }

        private fun Path.polygon(vararg xy: Float) {
            moveTo(xy[0], xy[1])
            for (i in 2 until xy.size step 2) lineTo(xy[i], xy[i + 1])
            close()
        }
    }
}
