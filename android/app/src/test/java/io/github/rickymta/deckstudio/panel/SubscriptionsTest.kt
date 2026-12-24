package io.github.rickymta.deckstudio.panel

import io.github.rickymta.deckstudio.panel.Subscriptions.Want
import io.github.rickymta.deckstudio.protocol.PanelPage
import io.github.rickymta.deckstudio.protocol.WidgetDef
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Assert.assertEquals
import org.junit.Test

class SubscriptionsTest {
    private fun page(vararg types: String) =
        PanelPage("p", "P", types.mapIndexed { i, t -> WidgetDef("w$i", t, i, 0, 1, 1) })

    @Test fun deckPage_is_the_page_option_of_the_button_grid() {
        val office = WidgetDef("d", "deck", 0, 0, 12, 6, buildJsonObject { put("page", "office") })
        assertEquals("office", Subscriptions.deckPage(PanelPage("p", "P", listOf(office))))
        assertEquals("", Subscriptions.deckPage(page("clock", "deck")))
        assertEquals(null, Subscriptions.deckPage(page("clock")))
        assertEquals(null, Subscriptions.deckPage(null))
    }

    @Test fun want_follows_the_widgets_on_the_page() {
        for (type in listOf("metric", "chart", "memory")) {
            assertEquals(type, Want(stats = true, procs = false), Subscriptions.want(page("clock", type), paused = false))
        }
        assertEquals(Want(stats = false, procs = true), Subscriptions.want(page("processes"), paused = false))
        assertEquals(Want(stats = true, procs = true), Subscriptions.want(page("processes", "metric"), paused = false))
        assertEquals(Want(stats = false, procs = false), Subscriptions.want(page("deck", "media", "fromTheFuture"), paused = false))
        assertEquals(Want(stats = false, procs = false), Subscriptions.want(page("processes", "metric"), paused = true))
        assertEquals(Want(stats = false, procs = false), Subscriptions.want(null, paused = false))
    }
}
