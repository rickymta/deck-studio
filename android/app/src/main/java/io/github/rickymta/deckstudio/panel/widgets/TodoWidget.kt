package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import android.view.MotionEvent
import android.view.ViewConfiguration
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.TodoRows
import io.github.rickymta.deckstudio.panel.WidgetFactory
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.panel.flag
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.AgendaLogic
import io.github.rickymta.deckstudio.slides.DashTheme
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/**
 * The to-do list. A tap on a check circle ticks the item at once, in [PanelData] so that every
 * widget agrees; the agent confirms with an `agenda`. The list scrolls vertically by itself.
 * Horizontal movement is never claimed (no requestDisallowInterceptTouchEvent), so the pager can
 * always take a swipe.
 */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class TodoWidget(
    context: Context,
    def: WidgetDef,
    data: PanelData,
    private val actions: WidgetFactory.Actions,
) : WidgetView(context, def, data) {
    override val kinds = setOf(PanelData.Kind.TODOS)

    private val showDone = def.options.flag("showDone", true)
    private val stacked = TodoRows.stacked(def.w, def.h)
    private val slop = ViewConfiguration.get(context).scaledTouchSlop

    private var rows: List<TodoRows.Row> = emptyList()

    // Set in arrange(): sizes for text(), the rest in pixels.
    private var titles: List<String> = emptyList()
    private var details: List<String?> = emptyList()
    private var titleSize = 0f
    private var detailSize = 0f
    private var box = 0f
    private var textX = 0f
    private var listT = 0f
    private var listB = 0f
    private var rowH = 0f

    private var scroll = 0f

    // The current gesture.
    private var downX = 0f
    private var downY = 0f
    private var lastY = 0f
    private var moved = false
    private var scrolling = false

    override fun refresh(): Boolean {
        val next = TodoRows.of(data.todos, showDone)
        if (next == rows) return false
        rows = next
        return true
    }

    override fun arrange() {
        val em = clampDp(min(width, height) * 0.066f, 10f, 16f)
        titleSize = size(em)
        detailSize = titleSize * DETAIL
        box = em * 1.25f
        textX = pad + box + em * GAP
        listT = belowLabel + height * 0.03f
        listB = height - pad
        val lines = if (stacked) LINE * (1 + DETAIL) else LINE
        rowH = max(em * (lines + 0.84f), MIN_ROW_DP * density) // no lower than a finger can hit
        val room = width - pad - textX
        details = rows.map { row -> row.detail(stacked)?.let { fit(it, detailSize, room) } }
        titles = rows.mapIndexed { i, row ->
            val beside = details[i]?.takeIf { !stacked }?.let { measure(it, detailSize) + em * GAP } ?: 0f
            fit(row.title, titleSize, room - beside)
        }
        scroll = scroll.coerceIn(0f, maxScroll())
    }

    private fun maxScroll() = TodoRows.maxScroll(rows.size, rowH, listB - listT)

    override fun onDraw(canvas: Canvas) {
        drawCard(canvas)
        label(canvas, "To-do", DashTheme.CPU)
        if (rows.isEmpty()) {
            empty(canvas, "Nothing to do")
            return
        }
        canvas.save()
        canvas.clipRect(0f, listT, width.toFloat(), listB)
        var i = (scroll / rowH).toInt()
        var y = listT + i * rowH - scroll
        while (i < rows.size && y < listB) {
            drawRow(canvas, rows[i], titles[i], details[i], y + rowH / 2)
            i++
            y += rowH
        }
        canvas.restore()
        val max = maxScroll()
        if (max > 0f) {
            val track = listB - listT
            val thumb = track * track / (track + max)
            val top = listT + (track - thumb) * (scroll / max)
            val x = width - pad / 2
            seg(canvas, x, top, x, top + thumb, DashTheme.LINE, size(2 * density))
        }
    }

    private fun drawRow(c: Canvas, row: TodoRows.Row, title: String, detail: String?, cy: Float) {
        val r = box / 2
        val cx = pad + r
        val stroke = size(1.5f * density)
        if (row.done) {
            dot(c, cx, cy, r, DONE_ACCENT)
            seg(c, cx - r * 0.38f, cy + r * 0.05f, cx - r * 0.1f, cy + r * 0.33f, DashTheme.CARD, stroke)
            seg(c, cx - r * 0.1f, cy + r * 0.33f, cx + r * 0.4f, cy - r * 0.28f, DashTheme.CARD, stroke)
        } else {
            val inner = r - 0.75f * density
            outline(c, cx - inner, cy - inner, cx + inner, cy + inner, DashTheme.MUTED, size(inner), stroke)
        }
        val under = stacked && detail != null
        val em = u(titleSize)
        val titleY = if (under) cy - em * DETAIL * LINE / 2 else cy
        val color = if (row.done) DONE_TEXT else DashTheme.TEXT
        val w = text(c, title, textX, baseline(titleY, titleSize), titleSize, color)
        if (row.done) seg(c, textX, titleY + em * 0.06f, textX + w, titleY + em * 0.06f, color, size(density))
        if (detail != null) {
            val muted = if (row.done) DONE_MUTED else DashTheme.MUTED
            if (under) {
                text(c, detail, textX, baseline(cy + em * LINE / 2, detailSize), detailSize, muted)
            } else {
                text(c, detail, width - pad - measure(detail, detailSize), baseline(cy, detailSize), detailSize, muted)
            }
        }
    }

    @SuppressLint("ClickableViewAccessibility") // drawn rows, there is no child to click
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                downX = event.x
                downY = event.y
                moved = false
                scrolling = false
            }
            // A second finger can never be a tap; it is not ours to track either.
            MotionEvent.ACTION_POINTER_DOWN -> moved = true
            MotionEvent.ACTION_POINTER_UP -> scrolling = false // go on from where the other finger is
            MotionEvent.ACTION_MOVE -> drag(event.x, event.y)
            MotionEvent.ACTION_UP -> if (!moved) tap(downX, downY)
            MotionEvent.ACTION_CANCEL -> moved = true
        }
        return true
    }

    private fun drag(x: Float, y: Float) {
        val dx = abs(x - downX)
        val dy = abs(y - downY)
        if (dx > slop || dy > slop) moved = true
        if (moved && !scrolling && dy > dx && downY in listT..listB) {
            scrolling = true
            lastY = y
        }
        if (!scrolling) return
        val next = (scroll + lastY - y).coerceIn(0f, maxScroll())
        lastY = y
        if (next != scroll) {
            scroll = next
            invalidate()
        }
    }

    private fun tap(x: Float, y: Float) {
        if (y > listB || x > max(textX, HIT_DP * density)) return
        val row = rows.getOrNull(TodoRows.at(y - listT, scroll, rowH, rows.size)) ?: return
        if (!actions.todoSet(row.id, !row.done)) return
        data.todos = AgendaLogic.toggled(data.todos, row.id, !row.done)
        data.changed(PanelData.Kind.TODOS)
    }

    private companion object {
        const val MIN_ROW_DP = 32f

        /** Width of the strip at the left edge that ticks. */
        const val HIT_DP = 48f

        /** Size of the due date and the note against the title. */
        const val DETAIL = 0.8f

        /** Space between the parts of a row against the title's size. */
        const val GAP = 0.7f

        // Done items: the normal colours at 45 %.
        const val DONE_ACCENT = 0x732DD4BF
        const val DONE_TEXT = 0x73F1F3F7
        const val DONE_MUTED = 0x738B93A4
    }
}
