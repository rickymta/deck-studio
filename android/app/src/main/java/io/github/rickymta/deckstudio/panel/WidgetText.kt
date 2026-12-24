package io.github.rickymta.deckstudio.panel

import io.github.rickymta.deckstudio.protocol.Todo
import io.github.rickymta.deckstudio.protocol.Weather
import io.github.rickymta.deckstudio.slides.AgendaLogic
import io.github.rickymta.deckstudio.slides.Format
import io.github.rickymta.deckstudio.slides.WeatherIcons
import io.github.rickymta.deckstudio.slides.WxIcon
import java.util.Locale
import kotlin.math.max
import kotlin.math.roundToInt

/** What the widgets say, by the same rules as the desktop preview. */
object WidgetText {
    /** A piece of a big value; a [unit] is drawn small and muted. */
    data class Part(val text: String, val unit: Boolean)

    private val PARTS = Regex("""[\d.:]+|[^\d.:\s]+""")
    private const val LOW_BATTERY_PCT = 20

    /** "DESK · 12 ms · 80%", without the parts that are not known. */
    fun status(agentName: String?, latencyMs: Long?, battery: Pair<Int, Boolean>?): String =
        listOfNotNull(agentName, latencyMs?.let { "$it ms" }, battery?.let { "${it.first}%" }).joinToString(" · ")

    /** "12d 4h" is 12, unit d, 4, unit h; a text without digits has no units. */
    fun valueParts(s: String): List<Part> {
        val hasDigits = s.any { it in '0'..'9' }
        return PARTS.findAll(s).map { m -> Part(m.value, hasDigits && m.value.none { it in '0'..'9' }) }.toList()
    }

    /** Name of a WMO weather code. */
    fun condition(code: Int): String {
        val icon = WeatherIcons.forCode(code)
        // The icon of an unknown code is a cloud, but its name is not known.
        return if (icon == WxIcon.CLOUDY && code != 3) "Unknown" else WeatherIcons.label(icon)
    }

    fun batteryLow(pct: Int, charging: Boolean): Boolean = pct <= LOW_BATTERY_PCT && !charging
}

/** The texts of the weather widget. */
data class WeatherModel(
    val place: String,
    val code: Int,
    val isDay: Boolean,
    val temp: String,
    val condition: String,
    /** Today's "31° / 24°"; empty when unknown. */
    val range: String,
    val wind: String,
    val days: List<Day>,
    /** "updated 5 h ago" once it is too old to pass for the weather now. */
    val age: String?,
) {
    data class Day(val name: String, val code: Int, val max: String, val min: String)

    val placeLine: String get() = if (range.isEmpty()) place else "$place · $range"

    companion object {
        private const val FORECAST_DAYS = 5

        private fun degrees(c: Double) = Format.temp(c.toFloat())

        fun of(w: Weather, forecast: Boolean, now: Long, locale: Locale) = WeatherModel(
            place = w.place.name,
            code = w.current.code,
            isDay = w.current.isDay,
            temp = degrees(w.current.tempC),
            condition = WidgetText.condition(w.current.code),
            range = w.daily.firstOrNull()?.let { "${degrees(it.maxC)} / ${degrees(it.minC)}" }.orEmpty(),
            wind = "${w.current.windKmh.roundToInt()} km/h",
            days = if (!forecast) emptyList() else w.daily.take(FORECAST_DAYS).map {
                Day(TimeText.weekday(it.date, locale), it.code, degrees(it.maxC), degrees(it.minC))
            },
            age = AgendaLogic.updatedAgo(w.updatedAt, now),
        )
    }
}

/** The rows of the to-do widget and the arithmetic of its scrolling. */
object TodoRows {
    data class Row(val id: String, val title: String, val due: String?, val note: String?, val done: Boolean) {
        /** What stands with the title: under it ([stacked]) there is room for the note too. */
        fun detail(stacked: Boolean): String? =
            if (stacked) listOfNotNull(due, note).joinToString(" · ").ifEmpty { null } else due
    }

    /** Open items first; [showDone] false leaves the others out. */
    fun of(todos: List<Todo>, showDone: Boolean): List<Row> = AgendaLogic.sorted(todos)
        .filter { showDone || !it.done }
        .map { Row(it.id, it.title, AgendaLogic.dueLabel(it.due, it.dueTime), firstLine(it.note), it.done) }

    private fun firstLine(note: String): String? = note.lineSequence().map(String::trim).firstOrNull(String::isNotEmpty)

    /** A narrow, tall list ([w] x [h] cells) has room for a second line; else the due date is next to the title. */
    fun stacked(w: Int, h: Int): Boolean = w < 6 && h >= 4

    fun maxScroll(count: Int, rowH: Float, viewH: Float): Float = max(0f, count * rowH - viewH)

    /** Index of the row [y] pixels below the top of the list; -1 when there is none. */
    fun at(y: Float, scroll: Float, rowH: Float, count: Int): Int {
        if (y < 0f || rowH <= 0f) return -1
        val i = ((y + scroll) / rowH).toInt()
        return if (i < count) i else -1
    }
}
