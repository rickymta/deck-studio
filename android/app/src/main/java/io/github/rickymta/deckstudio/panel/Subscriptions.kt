package io.github.rickymta.deckstudio.panel

import io.github.rickymta.deckstudio.protocol.PanelPage

/** What the visible page needs from the agent: live streams and a page of buttons. */
object Subscriptions {
    data class Want(val stats: Boolean, val procs: Boolean)

    val NONE = Want(stats = false, procs = false)

    private val STATS_TYPES = setOf("metric", "chart", "memory")

    /** stats for metric/chart/memory, procs for processes; nothing while paused or without a page. */
    fun want(page: PanelPage?, paused: Boolean): Want {
        if (paused || page == null) return NONE
        return Want(
            stats = page.widgets.any { it.type in STATS_TYPES },
            procs = page.widgets.any { it.type == "processes" },
        )
    }

    /** The deck page the button grid of [page] starts on ("" is the home page); null without a grid. */
    fun deckPage(page: PanelPage?): String? =
        page?.widgets?.firstOrNull { it.type == "deck" }?.options?.string("page")
}
