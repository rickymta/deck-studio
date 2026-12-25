package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.TimeText
import io.github.rickymta.deckstudio.panel.WidgetText
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.panel.flag
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashTheme
import java.util.Locale
import java.util.TimeZone
import kotlin.math.min

/** The phone's time straight on the page, with the date, a line about the connection and the phone's battery. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class ClockWidget(context: Context, def: WidgetDef, data: PanelData) : WidgetView(context, def, data) {
    override val kinds = setOf(PanelData.Kind.CLOCK, PanelData.Kind.STATUS)

    private val withSeconds = def.options.flag("seconds", true)
    private val withDate = def.options.flag("date", true)
    private val withStatus = def.options.flag("status", false)
    private val hour12 = def.options.flag("hour12", false)

    private val datePattern = datePattern("EEEEMMMMd")

    /** Everything shown; an option that is off leaves its part empty. */
    private data class Face(val time: String, val seconds: String, val amPm: String, val date: String, val agent: String, val latencyMs: Long?, val battery: Pair<Int, Boolean>?)

    private var face = Face("", "", "", "", "", null, null)

    // Set in arrange(): sizes for text(), the rest in pixels.
    private var digits = 0f
    private var statusSize = 0f
    private var dateSize = 0f
    private var statusY = 0f
    private var digitsTop = 0f
    private var dateY = 0f
    private var statusName = ""
    private var statusRest = ""
    private var dateFit = ""

    /** Size of the battery's percentage beside the digits; 0 where it only fits into the status line. */
    private var batterySize = 0f

    override fun refresh(): Boolean {
        val now = System.currentTimeMillis()
        val zone = TimeZone.getDefault()
        val (time, seconds) = TimeText.clock(now, zone, hour12)
        val next = Face(
            time = time,
            seconds = if (withSeconds) seconds else "",
            amPm = if (hour12) TimeText.amPm(now, zone) else "",
            date = if (withDate) TimeText.date(now, datePattern, zone, Locale.getDefault()) else "",
            agent = if (withStatus) data.agentName.orEmpty() else "",
            latencyMs = if (withStatus) data.latencyMs else null,
            battery = if (withStatus) data.battery else null,
        )
        if (next == face) return false
        face = next
        return true
    }

    override fun arrange() {
        val room = width - 2 * barePad
        val short = min(width, height)
        statusSize = size(clampDp(short * 0.06f, 8f, 14f))
        dateSize = size(clampDp(short * 0.09f, 9f, 19f))

        val aside = withSeconds || hour12
        val tall = 0.9f - (if (withDate) 0.18f else 0f) - (if (withStatus) 0.1f else 0f)
        digits = size(min(width * (if (aside) 0.31f else 0.38f), height * tall))
        // Measured with fixed digits, so the size does not jump when the hour gets shorter.
        val w = measure("00:00", digits, light = true) + if (aside) asideOffset() + measure("AM", digits * ASIDE) else 0f
        if (w > room) digits *= room / w

        val gap = height * 0.04f
        val statusH = if (withStatus) u(statusSize) * LINE + gap else 0f
        val digitsH = u(digits) * DIGITS_LINE
        val dateH = if (withDate) gap + u(dateSize) * LINE else 0f
        val top = (height - statusH - digitsH - dateH) / 2
        statusY = top + u(statusSize) * LINE / 2
        digitsTop = top + statusH
        dateY = digitsTop + digitsH + gap + u(dateSize) * LINE / 2

        dateFit = fit(face.date, dateSize, room)
        // Measured full, so it does not move to the status line and back.
        val beside = digits * ASIDE * BATTERY
        val batteryW = u(beside) * (BATTERY_GLYPH + BATTERY_GAP) + measure("100%", beside)
        val free = width - 2 * barePad - measure("00:00", digits, light = true) - asideOffset()
        val fitted = beside * min(1f, free / batteryW)
        batterySize = if (withStatus && fitted >= statusSize * BATTERY_LEAST) fitted else 0f

        val line = WidgetText.status(data.agentName, face.latencyMs, face.battery.takeIf { batterySize == 0f })
        val status = fit(if (withStatus) line else "", statusSize, room - u(statusSize) * DOT * 2)
        val nameEnd = min(face.agent.length, status.length)
        statusName = status.substring(0, nameEnd)
        statusRest = status.substring(nameEnd)
    }

    private fun asideOffset() = u(digits) * 0.105f

    override fun onDraw(canvas: Canvas) {
        val left = barePad
        if (statusName.isNotEmpty() || statusRest.isNotEmpty()) {
            val dot = u(statusSize) * DOT
            dot(canvas, left + dot / 2, statusY, dot / 2, if (face.agent.isEmpty()) DashTheme.MUTED else CONNECTED)
            val x = left + dot * 2
            val y = baseline(statusY, statusSize)
            val nameW = text(canvas, statusName, x, y, statusSize, DashTheme.TEXT)
            text(canvas, statusRest, x + nameW, y, statusSize, DashTheme.MUTED)
        }
        val em = u(digits)
        val w = text(canvas, face.time, left, baseline(digitsTop + em * DIGITS_LINE / 2, digits), digits, DashTheme.TEXT, light = true)
        val x = left + w + asideOffset()
        val first = digits * ASIDE
        if (withSeconds) text(canvas, face.seconds, x, baseline(digitsTop + em * 0.186f, first), first, DashTheme.MUTED, light = true)
        if (hour12) {
            val small = first * 0.7f
            text(canvas, face.amPm, x, baseline(digitsTop + em * (if (withSeconds) 0.53f else 0.16f), small), small, DashTheme.MUTED, light = true)
        }
        val battery = face.battery
        if (battery != null && batterySize > 0f) {
            val cy = digitsTop + em * BATTERY_Y
            val glyph = u(batterySize) * BATTERY_GLYPH
            battery(canvas, x, cy, glyph, battery)
            val color = if (WidgetText.batteryLow(battery.first, battery.second)) DashTheme.TEMP_HOT else DashTheme.TEXT
            text(canvas, "${battery.first}%", x + glyph + u(batterySize) * BATTERY_GAP, baseline(cy, batterySize), batterySize, color)
        }
        if (withDate) text(canvas, dateFit, left, baseline(dateY, dateSize), dateSize, DashTheme.MUTED)
    }

    private companion object {
        const val CONNECTED = 0xFF34D399.toInt()

        /** Height of the line of digits against their size. */
        const val DIGITS_LINE = 0.9f

        /** Size of the seconds against the digits. */
        const val ASIDE = 0.3f

        /** Size of the battery's percentage against the seconds; its symbol and the gap against that. */
        const val BATTERY = 0.6f
        const val BATTERY_GLYPH = 1.5f
        const val BATTERY_GAP = 0.3f

        /** Smaller than this against the status line, it is no easier to read than in there. */
        const val BATTERY_LEAST = 1.2f

        /** Middle of the battery against the size of the digits: level with their lower end. */
        const val BATTERY_Y = 0.72f

        /** Diameter of the status dot, and the gap after it, against the text. */
        const val DOT = 0.6f
    }
}
