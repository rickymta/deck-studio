package io.github.rickymta.deckstudio.panel

import io.github.rickymta.deckstudio.protocol.PanelPage
import io.github.rickymta.deckstudio.protocol.WidgetDef
import org.junit.Assert.assertEquals
import org.junit.Test

class PanelModelTest {
    private fun w(id: String, x: Int, y: Int, w: Int, h: Int) = WidgetDef(id, "note", x, y, w, h)
    private fun ids(widgets: List<WidgetDef>) = widgets.map { it.id }

    @Test fun sanitize_drops_off_grid_and_overlapping_widgets_and_keeps_order() {
        val page = PanelPage(
            "p", "Page",
            listOf(
                w("b", 6, 0, 6, 3),
                w("a", 0, 0, 6, 3),
                w("tooWide", 7, 3, 6, 1),
                w("tooTall", 0, 5, 1, 2),
                w("negative", -1, 3, 2, 1),
                w("noSize", 0, 3, 0, 1),
                w("huge", 1, 3, Int.MAX_VALUE, 1),
                w("overlapsA", 5, 2, 1, 2),
                w("touchesA", 0, 3, 12, 3),
            ),
        )
        val out = PanelModel.sanitize(listOf(page))
        assertEquals(listOf("b", "a", "touchesA"), ids(out.single().widgets))
        assertEquals("Page", out.single().name)
    }

    @Test fun a_dropped_widget_does_not_block_later_ones() {
        val page = PanelPage("p", "P", listOf(w("off", 11, 0, 2, 1), w("ok", 11, 0, 1, 1)))
        assertEquals(listOf("ok"), ids(PanelModel.sanitize(listOf(page)).single().widgets))
    }

    @Test fun empty_panel_gives_the_three_default_pages() {
        val pages = PanelModel.sanitize(emptyList())
        assertEquals(listOf("system", "deck", "planner"), pages.map { it.id })
        assertEquals(PanelModel.defaults, pages)
    }

    @Test fun default_pages_match_the_agents_templates_and_are_valid() {
        assertEquals(PanelModel.defaults, PanelModel.sanitize(PanelModel.defaults))
        fun row(d: WidgetDef) = "${d.type} ${d.x},${d.y},${d.w},${d.h} ${d.options}"
        val (system, deck, planner) = PanelModel.defaults
        assertEquals(
            listOf(
                """chart 0,0,6,3 {"source":"cpu"}""",
                """chart 6,0,6,3 {"source":"gpu"}""",
                """memory 0,3,6,3 {}""",
                """chart 6,3,6,3 {"source":"net"}""",
            ),
            system.widgets.map(::row),
        )
        assertEquals(listOf("deck 0,0,12,6 {}"), deck.widgets.map(::row))
        assertEquals(
            listOf(
                """clock 0,0,4,2 {"seconds":true,"date":true,"status":false,"hour12":false}""",
                """weather 0,2,4,4 {"forecast":true}""",
                """calendar 4,0,4,6 {"weekStart":"mon"}""",
                """todo 8,0,4,6 {"showDone":true}""",
            ),
            planner.widgets.map(::row),
        )
        val all = PanelModel.defaults.flatMap { ids(it.widgets) }
        assertEquals(all.size, all.toSet().size)
    }

    @Test fun page_removed_falls_back_to_first() {
        assertEquals("a", PanelModel.pick("gone", "gone", listOf("a", "b")))
    }

    @Test fun pick_prefers_wanted_then_current_then_first() {
        val ids = listOf("a", "b", "c")
        assertEquals("c", PanelModel.pick("c", "b", ids))
        assertEquals("b", PanelModel.pick("gone", "b", ids))
        assertEquals("b", PanelModel.pick(null, "b", ids))
        assertEquals("a", PanelModel.pick(null, null, ids))
    }
}
