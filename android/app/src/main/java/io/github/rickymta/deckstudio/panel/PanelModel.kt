package io.github.rickymta.deckstudio.panel

import io.github.rickymta.deckstudio.protocol.PanelPage
import io.github.rickymta.deckstudio.protocol.WidgetDef
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Which pages and widgets the phone shows. Pure, so the rules are unit-tested. */
object PanelModel {
    /** Pages to show: the agent's, minus widgets that leave the grid or overlap an earlier one. Empty input -> [defaults]. */
    fun sanitize(pages: List<PanelPage>): List<PanelPage> {
        if (pages.isEmpty()) return defaults
        return pages.map { page ->
            val kept = ArrayList<WidgetDef>(page.widgets.size)
            for (w in page.widgets) if (onGrid(w) && kept.none { overlaps(it, w) }) kept += w
            page.copy(widgets = kept)
        }
    }

    /** The page to show after the list changed: [wanted] if present, else [current] if present, else the first. */
    fun pick(wanted: String?, current: String?, ids: List<String>): String =
        wanted?.takeIf { it in ids } ?: current?.takeIf { it in ids } ?: ids.first()

    // Written so that no sum can overflow on a hostile size.
    private fun onGrid(d: WidgetDef): Boolean =
        d.w in 1..PanelGrid.COLS && d.h in 1..PanelGrid.ROWS &&
            d.x in 0..PanelGrid.COLS - d.w && d.y in 0..PanelGrid.ROWS - d.h

    private fun overlaps(a: WidgetDef, b: WidgetDef): Boolean =
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h

    /** System / Deck / Planner, used until (or unless) the agent sends `panel`. Same as the agent's templates. */
    val defaults: List<PanelPage> = listOf(
        PanelPage(
            "system", "System",
            listOf(
                widget("system-chart", "chart", 0, 0, 6, 3) { put("source", "cpu") },
                widget("system-chart-2", "chart", 6, 0, 6, 3) { put("source", "gpu") },
                widget("system-memory", "memory", 0, 3, 6, 3),
                widget("system-chart-3", "chart", 6, 3, 6, 3) { put("source", "net") },
            ),
        ),
        PanelPage("deck", "Deck", listOf(widget("deck-deck", "deck", 0, 0, 12, 6))),
        PanelPage(
            "planner", "Planner",
            listOf(
                widget("planner-clock", "clock", 0, 0, 4, 2) {
                    put("seconds", true)
                    put("date", true)
                    put("status", false)
                    put("hour12", false)
                },
                widget("planner-weather", "weather", 0, 2, 4, 4) { put("forecast", true) },
                widget("planner-calendar", "calendar", 4, 0, 4, 6) { put("weekStart", "mon") },
                widget("planner-todo", "todo", 8, 0, 4, 6) { put("showDone", true) },
            ),
        ),
    )

    private fun widget(
        id: String, type: String, x: Int, y: Int, w: Int, h: Int,
        options: JsonObjectBuilder.() -> Unit = {},
    ): WidgetDef {
        val json: JsonObject = buildJsonObject(options)
        return WidgetDef(id, type, x, y, w, h, json)
    }
}
