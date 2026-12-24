package io.github.rickymta.deckstudio.panel

import android.content.Context
import android.graphics.Bitmap
import android.view.View
import io.github.rickymta.deckstudio.panel.widgets.DeckWidget
import io.github.rickymta.deckstudio.panel.widgets.PlaceholderWidget
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.ui.DeckGridView
import io.github.rickymta.deckstudio.ui.DeckGroup
import io.github.rickymta.deckstudio.ui.IconCache

/** Builds the View of a widget and keeps track of the live deck grids. Main thread only. */
class WidgetFactory(val data: PanelData, val actions: Actions, val icons: IconCache<Bitmap>) {
    /** What a widget may ask of the agent. `page` is the button page (of `deck.json`) that was touched. */
    interface Actions {
        fun todoSet(id: String, done: Boolean)
        fun mediaCmd(cmd: String)
        fun press(id: String, page: String?)
        fun release(id: String, page: String?)
        fun cancel(id: String, page: String?)
        fun setLevel(id: String, page: String?, v: Int)
    }

    /** Fan-out of layout, state and every cancel path to the deck grids of all pages. */
    val decks = DeckGroup<DeckGridView>()

    /** Every live deck grid. */
    val deckViews: List<DeckGridView> get() = decks.members

    /** A type this app version does not know gets a [PlaceholderWidget]. */
    fun create(context: Context, def: WidgetDef): View = when (def.type) {
        "deck" -> DeckWidget(context, actions, icons).also(decks::add)
        else -> PlaceholderWidget(context, def, data)
    }
}
