package io.github.rickymta.deckstudio.panel

import android.content.Context
import android.graphics.Bitmap
import android.view.View
import io.github.rickymta.deckstudio.panel.widgets.BatteryWidget
import io.github.rickymta.deckstudio.panel.widgets.CalendarWidget
import io.github.rickymta.deckstudio.panel.widgets.ChartWidget
import io.github.rickymta.deckstudio.panel.widgets.ClockWidget
import io.github.rickymta.deckstudio.panel.widgets.CountdownWidget
import io.github.rickymta.deckstudio.panel.widgets.DeckWidget
import io.github.rickymta.deckstudio.panel.widgets.MediaWidget
import io.github.rickymta.deckstudio.panel.widgets.MemoryWidget
import io.github.rickymta.deckstudio.panel.widgets.MetricWidget
import io.github.rickymta.deckstudio.panel.widgets.NoteWidget
import io.github.rickymta.deckstudio.panel.widgets.PlaceholderWidget
import io.github.rickymta.deckstudio.panel.widgets.ProcessesWidget
import io.github.rickymta.deckstudio.panel.widgets.SpeakerWidget
import io.github.rickymta.deckstudio.panel.widgets.TodoWidget
import io.github.rickymta.deckstudio.panel.widgets.WeatherWidget
import io.github.rickymta.deckstudio.panel.widgets.WorldClockWidget
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.ui.DeckGridView
import io.github.rickymta.deckstudio.ui.DeckGroup
import io.github.rickymta.deckstudio.ui.IconCache

/** Builds the View of a widget and keeps track of the live deck grids. Main thread only. */
class WidgetFactory(val data: PanelData, val actions: Actions, val icons: IconCache<Bitmap>) {
    /** What a widget may ask of the agent. `page` is the button page (of `deck.json`) that was touched. */
    interface Actions {
        /** False when it could not be sent: the to-do then stays as it is. */
        fun todoSet(id: String, done: Boolean): Boolean
        fun mediaCmd(cmd: String)
        fun toggleSpeaker()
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
        "clock" -> ClockWidget(context, def, data)
        "worldClock" -> WorldClockWidget(context, def, data)
        "countdown" -> CountdownWidget(context, def, data)
        "calendar" -> CalendarWidget(context, def, data)
        "weather" -> WeatherWidget(context, def, data)
        "todo" -> TodoWidget(context, def, data, actions)
        "note" -> NoteWidget(context, def, data)
        "battery" -> BatteryWidget(context, def, data)
        "metric" -> MetricWidget(context, def, data)
        "chart" -> ChartWidget(context, def, data)
        "memory" -> MemoryWidget(context, def, data)
        "processes" -> ProcessesWidget(context, def, data)
        "media" -> MediaWidget(context, def, data, actions, icons)
        "speaker" -> SpeakerWidget(context, def, data, actions)
        "deck" -> DeckWidget(context, actions, icons).also { decks.add(it, def.options.string("page")) }
        else -> PlaceholderWidget(context, def, data)
    }
}
