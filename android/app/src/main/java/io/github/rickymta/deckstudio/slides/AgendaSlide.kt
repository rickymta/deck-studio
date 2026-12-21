package io.github.rickymta.deckstudio.slides

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.graphics.Canvas
import android.graphics.Paint
import android.text.format.DateFormat
import android.view.MotionEvent
import android.view.ViewConfiguration
import io.github.rickymta.deckstudio.protocol.Agenda
import io.github.rickymta.deckstudio.protocol.Todo
import io.github.rickymta.deckstudio.protocol.Weather
import java.text.DateFormatSymbols
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale
import java.util.TimeZone
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/**
 * Slide 4: clock, weather (now + 5 days), month calendar and the to-do list.
 * Redraws only on new data, on the minute tick, on month navigation and while the to-do list is
 * dragged; nothing animates. Touch: the to-do list scrolls vertically on its own; horizontal
 * movement is never claimed here (no requestDisallowInterceptTouchEvent), so [SlidePager] can
 * always take a swipe. A toggle needs a DOWN and UP within touch slop on a checkbox.
 */
class AgendaSlide(context: Context) : DashView(context) {
    /** Called right after the local toggle; the agent confirms with an `agenda`. */
    var onToggle: ((id: String, done: Boolean) -> Unit)? = null

    /** False while the agent cannot receive a toggle (not connected): taps then change nothing. */
    var canToggle: () -> Boolean = { true }

    private val density = resources.displayMetrics.density
    private val slop = ViewConfiguration.get(context).scaledTouchSlop

    // ---- data
    private var weather: Weather? = null
    private var rawTodos: List<Todo> = emptyList()
    private var todos: List<Todo> = emptyList()
    private var subs: Array<String?> = emptyArray()
    private var titleFit: Array<String> = emptyArray()
    private var subFit: Array<String?> = emptyArray()
    private var nowText = ""
    private var dayTemps: Array<String> = emptyArray()
    private var dueDates: Set<String> = emptySet()

    // ---- derived once per change (never in onDraw)
    private var clockText = ""
    private var dayName = ""
    private var dateText = ""
    private var updatedText: String? = null
    private var condText = ""
    private var dayLabels: Array<String> = emptyArray()
    private var weekHeads: Array<String> = Array(7) { "" }
    private var monthTitle = ""
    private var rows: List<List<CalendarMonth.Cell>> = emptyList()
    private val today: Calendar = Calendar.getInstance()
    private var monthOffset = 0
    private var builtForDay = -1
    private var shownYear = 0
    private var shownMonth0 = 0

    // ---- geometry (set in onSizeChanged)
    private var pad = 0f
    private var gap = 0f
    private var topH = 0f
    private var leftW = 0f
    private var bottomT = 0f
    private var paneBottom = 0f
    private var listL = 0f
    private var listR = 0f
    private var listT = 0f
    private var listB = 0f
    private var rowH = 0f
    private var arrowHit = 0f
    private var listScroll = 0f

    // ---- touch
    private var downX = 0f
    private var downY = 0f
    private var lastY = 0f
    private var downInList = false
    private var moved = false
    private var scrolling = false

    // The Activity's looper, not View.postDelayed: on API < 24 a detached view's posts cannot be removed.
    private val handler = Handler(Looper.getMainLooper())
    private val gate = TickGate()
    private val ticker = object : Runnable {
        override fun run() {
            tickMinute()
            scheduleTick()
        }
    }

    init {
        tickMinute()
    }

    fun setWeather(w: Weather?) {
        weather = w
        rebuildWeather()
        invalidate()
    }

    fun setAgenda(a: Agenda) {
        rawTodos = a.todos
        processTodos()
        invalidate()
    }

    /** Recomputes everything that depends on the wall clock; redraws only if something changed. */
    fun tickMinute() {
        val now = System.currentTimeMillis()
        today.timeZone = TimeZone.getDefault()
        today.timeInMillis = now
        val loc = Locale.getDefault()
        val d = Date(now)
        val hm = SimpleDateFormat(if (DateFormat.is24HourFormat(context)) "HH:mm" else "h:mm a", loc).format(d)
        val day = SimpleDateFormat("EEEE", loc).format(d)
        val date = java.text.DateFormat.getDateInstance(java.text.DateFormat.LONG, loc).format(d)
        val upd = weather?.let { AgendaLogic.updatedAgo(it.updatedAt, now) }
        val dayKey = today.get(Calendar.YEAR) * 10000 + today.get(Calendar.MONTH) * 100 + today.get(Calendar.DAY_OF_MONTH)
        val calChanged = dayKey != builtForDay
        var changed = false
        if (hm != clockText || day != dayName || date != dateText) {
            clockText = hm; dayName = day; dateText = date
            changed = true
        }
        if (upd != updatedText) {
            updatedText = upd
            changed = true
        }
        if (calChanged) {
            builtForDay = dayKey
            rebuildCalendar()
            changed = true
        }
        if (changed) invalidate()
    }

    /** The host activity is resumed (true) or paused (false). The ticker runs only if also attached. */
    fun setActive(active: Boolean) = apply(gate.resumed(active))

    private fun apply(run: Boolean) {
        handler.removeCallbacks(ticker) // idempotent: never more than one chain
        if (run) {
            tickMinute()
            scheduleTick()
        }
    }

    private fun scheduleTick() {
        val now = System.currentTimeMillis()
        handler.postDelayed(ticker, 60_000L - now % 60_000L + 50L)
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        apply(gate.attached(true))
    }

    override fun onDetachedFromWindow() {
        apply(gate.attached(false))
        super.onDetachedFromWindow()
    }

    // ---------------------------------------------------------------- derived data

    private fun rebuildWeather() {
        val w = weather
        if (w == null) {
            dayLabels = emptyArray()
            dayTemps = emptyArray()
            nowText = ""
            condText = ""
            updatedText = null
            return
        }
        val short = DateFormatSymbols.getInstance(Locale.getDefault()).shortWeekdays
        dayLabels = Array(w.daily.size) { i ->
            AgendaLogic.dayOfWeek(w.daily[i].date)?.let { short.getOrNull(it) } ?: ""
        }
        dayTemps = Array(w.daily.size) { Format.temp(w.daily[it].maxC.toFloat()) + "/" + Format.temp(w.daily[it].minC.toFloat()) }
        nowText = Format.temp(w.current.tempC.toFloat())
        val icon = WeatherIcons.forCode(w.current.code)
        condText = "${WeatherIcons.label(icon)} · wind ${Math.round(w.current.windKmh)} km/h"
        updatedText = AgendaLogic.updatedAgo(w.updatedAt, System.currentTimeMillis())
    }

    private fun processTodos() {
        todos = AgendaLogic.sorted(rawTodos)
        subs = Array(todos.size) { i ->
            val t = todos[i]
            val note = t.note.lineSequence().map { it.trim() }.firstOrNull { it.isNotEmpty() }
            listOfNotNull(AgendaLogic.dueLabel(t.due, t.dueTime), note).joinToString(" · ").ifEmpty { null }
        }
        dueDates = AgendaLogic.dueDates(rawTodos)
        fitTodos()
        listScroll = listScroll.coerceIn(0f, maxScroll())
        rebuildCalendar()
    }

    /** Ellipsized titles/subtitles for the current width; recomputed on data or size change, never in onDraw. */
    private fun fitTodos() {
        if (width <= 0) {
            titleFit = Array(todos.size) { todos[it].title }
            subFit = subs
            return
        }
        val maxW = listR - (listL + u(18f) + u(10f))
        titleFit = Array(todos.size) { fit(todos[it].title, 13f, maxW) }
        subFit = Array(todos.size) { i -> subs[i]?.let { fit(it, 10f, maxW) } }
    }

    private fun rebuildCalendar() {
        val first = Calendar.getInstance().firstDayOfWeek
        val c = Calendar.getInstance().apply {
            clear()
            set(today.get(Calendar.YEAR), today.get(Calendar.MONTH), 1)
            add(Calendar.MONTH, monthOffset)
        }
        shownYear = c.get(Calendar.YEAR)
        shownMonth0 = c.get(Calendar.MONTH)
        val sym = DateFormatSymbols.getInstance(Locale.getDefault())
        monthTitle = "${sym.months[shownMonth0]} $shownYear"
        val short = sym.shortWeekdays
        weekHeads = Array(7) { short.getOrNull((first - 1 + it) % 7 + 1) ?: "" }
        rows = CalendarMonth.build(shownYear, shownMonth0, first, today, dueDates)
    }

    // ---------------------------------------------------------------- geometry

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        pad = u(12f)
        gap = u(10f)
        topH = u(118f)
        leftW = (w - 2 * pad - gap) * 1.05f / 2.05f
        bottomT = pad + topH + gap
        paneBottom = h - u(22f) // room for the page dots
        listL = pad + leftW + gap + u(12f)
        listR = w - pad - u(12f)
        listT = bottomT + u(34f)
        listB = paneBottom - u(8f)
        rowH = max(u(40f), 40f * density)
        arrowHit = 44f * density
        fitTodos()
        listScroll = listScroll.coerceIn(0f, maxScroll())
    }

    private fun maxScroll(): Float = max(0f, todos.size * rowH - (listB - listT))

    // ---------------------------------------------------------------- drawing

    override fun onDraw(c: Canvas) {
        c.drawColor(DashTheme.BG)
        if (width <= 0 || paneBottom <= bottomT) return
        drawClock(c)
        drawWeather(c)
        drawCalendar(c)
        drawTodos(c)
    }

    private fun drawClock(c: Canvas) {
        val l = pad
        val t = pad
        card(c, l, t, l + leftW, t + topH)
        val bigSize = 56f
        val baseY = t + topH / 2f + u(bigSize) * 0.35f
        val w = text(c, clockText, l + u(14f), baseY, bigSize, DashTheme.TEXT, light = true, maxW = leftW * 0.62f)
        val x = l + u(14f) + w + u(14f)
        val room = l + leftW - u(10f) - x
        if (room > u(20f)) {
            text(c, dayName, x, t + topH / 2f - u(2f), 15f, DashTheme.TEXT, maxW = room)
            text(c, dateText, x, t + topH / 2f + u(16f), 11f, DashTheme.MUTED, maxW = room)
        }
    }

    private fun drawWeather(c: Canvas) {
        val l = pad + leftW + gap
        val r = width - pad
        val t = pad
        card(c, l, t, r, t + topH)
        val w = weather
        if (w == null) {
            text(c, "Set a city in DeckStudio on your computer", l + u(14f), t + topH / 2f + u(4f), 12f, DashTheme.MUTED, maxW = r - l - u(28f))
            return
        }
        val p = u(12f)
        val icon = WeatherIcons.forCode(w.current.code)
        val isz = u(38f)
        weatherIcon(c, icon, w.current.isDay, l + p, t + u(8f), l + p + isz, t + u(8f) + isz)
        val tx = l + p + isz + u(8f)
        val tw = text(c, nowText, tx, t + u(8f) + u(32f), 32f, DashTheme.TEXT, light = true)
        val ix = tx + tw + u(12f)
        val room = r - p - ix
        text(c, w.place.name, ix, t + u(8f) + u(16f), 13f, DashTheme.TEXT, maxW = room)
        text(c, condText, ix, t + u(8f) + u(32f), 10f, DashTheme.MUTED, maxW = room)
        val upd = updatedText
        if (upd != null) text(c, upd, r - p, t + u(10f), 9f, DashTheme.WARN, align = Paint.Align.RIGHT, maxW = room)

        val n = min(5, w.daily.size)
        if (n > 0) {
            val colW = (r - l - 2 * p) / n
            for (i in 0 until n) {
                val d = w.daily[i]
                val cx = l + p + colW * (i + 0.5f)
                text(c, dayLabels[i], cx, t + u(62f), 10f, DashTheme.MUTED, align = Paint.Align.CENTER, maxW = colW - u(4f))
                weatherIcon(c, WeatherIcons.forCode(d.code), true, cx - u(9f), t + u(66f), cx + u(9f), t + u(84f))
                text(c, dayTemps[i], cx, t + u(100f), 10f, DashTheme.TEXT, align = Paint.Align.CENTER, maxW = colW - u(4f))
            }
        }
    }

    private fun drawCalendar(c: Canvas) {
        val l = pad
        val r = pad + leftW
        val t = bottomT
        card(c, l, t, r, paneBottom)
        val p = u(10f)
        val headY = t + u(22f)
        text(c, "◀", l + p + u(8f), headY, 14f, DashTheme.MUTED)
        text(c, "▶", r - p - u(8f), headY, 14f, DashTheme.MUTED, align = Paint.Align.RIGHT)
        text(c, monthTitle, (l + r) / 2f, headY, 14f, DashTheme.TEXT, bold = true, align = Paint.Align.CENTER, maxW = r - l - 2 * (p + u(34f)))
        val colW = (r - l - 2 * p) / 7f
        val headRowY = t + u(44f)
        for (i in 0..6) {
            text(c, weekHeads[i], l + p + colW * (i + 0.5f), headRowY, 9f, DashTheme.MUTED, align = Paint.Align.CENTER, maxW = colW - u(2f))
        }
        val gridT = t + u(50f)
        val cellH = (paneBottom - gridT - u(6f)) / 6f
        for (ri in 0 until rows.size) {
            val row = rows[ri]
            for (ci in 0 until 7) {
                val cell = row[ci]
                val cx = l + p + colW * (ci + 0.5f)
                val cy = gridT + cellH * (ri + 0.5f)
                val color = when {
                    !cell.inMonth -> OUT_OF_MONTH
                    cell.weekend -> DashTheme.WEEKEND
                    else -> DashTheme.TEXT
                }
                if (cell.isToday) {
                    outline(c, cx - u(13f), cy - u(11f), cx + u(13f), cy + u(11f), DashTheme.CPU, 5f, 2f, TODAY_FILL)
                }
                text(c, DAY_STRINGS[cell.day], cx, baseline(cy, 12f), 12f, color, align = Paint.Align.CENTER)
                if (cell.hasTodo) {
                    seg(c, cx - u(7f), cy + u(10f), cx + u(7f), cy + u(10f), DashTheme.WARN, 2f)
                }
            }
        }
    }

    private fun drawTodos(c: Canvas) {
        val l = pad + leftW + gap
        val r = width - pad
        val t = bottomT
        card(c, l, t, r, paneBottom)
        text(c, "To-do", l + u(12f), t + u(22f), 14f, DashTheme.TEXT, bold = true)
        if (todos.isEmpty()) {
            text(c, "Nothing to do. Add items in DeckStudio on your computer.", l + u(12f), t + u(52f), 11f, DashTheme.MUTED, maxW = r - l - u(24f))
            return
        }
        c.save()
        c.clipRect(listL - u(4f), listT, listR + u(4f), listB)
        val first = (listScroll / rowH).toInt()
        var i = first
        var y = listT + i * rowH - listScroll
        val box = u(18f)
        while (i < todos.size && y < listB) {
            val td = todos[i]
            val sub = subFit[i]
            val boxT = y + (rowH - box) / 2f
            if (td.done) {
                outline(c, listL, boxT, listL + box, boxT + box, DashTheme.GPU, 5f, 2f, DashTheme.GPU)
                seg(c, listL + box * 0.25f, boxT + box * 0.55f, listL + box * 0.43f, boxT + box * 0.73f, DashTheme.BG, 2f)
                seg(c, listL + box * 0.43f, boxT + box * 0.73f, listL + box * 0.76f, boxT + box * 0.3f, DashTheme.BG, 2f)
            } else {
                outline(c, listL, boxT, listL + box, boxT + box, DashTheme.CPU, 5f, 2f)
            }
            val tx = listL + box + u(10f)
            val maxW = listR - tx
            val color = if (td.done) DONE_TEXT else DashTheme.TEXT
            val titleY = if (sub != null) y + rowH * 0.45f else y + rowH / 2f + u(4.5f)
            text(c, titleFit[i], tx, titleY, 13f, color)
            if (td.done) {
                val w = min(maxW, measure(titleFit[i], 13f))
                seg(c, tx, titleY - u(4f), tx + w, titleY - u(4f), DONE_TEXT, 1.5f)
            }
            if (sub != null) text(c, sub, tx, y + rowH * 0.45f + u(14f), 10f, DashTheme.MUTED)
            i++
            y += rowH
        }
        c.restore()
        val max = maxScroll()
        if (max > 0f) {
            val trackH = listB - listT
            val thumbH = max(u(16f), trackH * trackH / (trackH + max))
            val ty = listT + (trackH - thumbH) * (listScroll / max)
            seg(c, r - u(5f), ty, r - u(5f), ty + thumbH, DashTheme.LINE, 3f)
        }
    }

    // ---------------------------------------------------------------- touch

    private fun inList(x: Float, y: Float) = todos.isNotEmpty() && x >= listL - u(4f) && x <= listR + u(4f) && y >= listT && y <= listB

    @Suppress("ClickableViewAccessibility")
    override fun onTouchEvent(ev: MotionEvent): Boolean {
        when (ev.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                downX = ev.x
                downY = ev.y
                lastY = ev.y
                moved = false
                scrolling = false
                downInList = inList(ev.x, ev.y)
            }
            // A second finger can never be a tap; it is not ours to track either.
            MotionEvent.ACTION_POINTER_DOWN -> moved = true
            MotionEvent.ACTION_MOVE -> {
                val dx = ev.x - downX
                val dy = ev.y - downY
                if (!moved && (abs(dx) > slop || abs(dy) > slop)) moved = true
                if (downInList && moved && !scrolling && abs(dy) > abs(dx)) {
                    scrolling = true
                    lastY = ev.y
                }
                if (scrolling) {
                    val next = (listScroll + lastY - ev.y).coerceIn(0f, maxScroll())
                    lastY = ev.y
                    if (next != listScroll) {
                        listScroll = next
                        invalidate()
                    }
                }
                // Horizontal movement is deliberately left alone: SlidePager decides on swipes.
            }
            MotionEvent.ACTION_UP -> if (!moved && !scrolling) tap(downX, downY)
            MotionEvent.ACTION_CANCEL -> {
                moved = true
                scrolling = false
            }
        }
        return true
    }

    private fun tap(x: Float, y: Float) {
        val calL = pad
        val calR = pad + leftW
        if (y >= bottomT && y <= bottomT + arrowHit) {
            when {
                x >= calL && x <= calL + arrowHit -> return shiftMonth(-1)
                x <= calR && x >= calR - arrowHit -> return shiftMonth(1)
                x > calL + arrowHit && x < calR - arrowHit -> return shiftMonth(-monthOffset) // title: back to this month
            }
        }
        if (!inList(x, y) || x > listL + max(u(40f), 44f * density)) return
        val idx = ((y - listT + listScroll) / rowH).toInt()
        val td = todos.getOrNull(idx) ?: return
        if (!canToggle()) return
        val done = !td.done
        rawTodos = AgendaLogic.toggled(rawTodos, td.id, done)
        processTodos()
        invalidate()
        onToggle?.invoke(td.id, done)
    }

    private fun shiftMonth(by: Int) {
        if (by == 0) return
        monthOffset += by
        rebuildCalendar()
        invalidate()
    }

    private companion object {
        const val OUT_OF_MONTH = 0xFF3A4152.toInt()
        const val TODAY_FILL = 0xFF1D2A4D.toInt()
        const val DONE_TEXT = 0xFF7D8DB0.toInt()
        val DAY_STRINGS = Array(32) { it.toString() }
    }
}
