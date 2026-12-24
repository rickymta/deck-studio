package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import io.github.rickymta.deckstudio.panel.WidgetCard
import io.github.rickymta.deckstudio.panel.WidgetFactory
import io.github.rickymta.deckstudio.slides.DashTheme
import io.github.rickymta.deckstudio.ui.DeckGridView
import io.github.rickymta.deckstudio.ui.IconCache

/** The button grid; a card stands in until the first layout. Everything about touch and drawing buttons is [DeckGridView]'s. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class DeckWidget(context: Context, actions: WidgetFactory.Actions, icons: IconCache<Bitmap>) : DeckGridView(context) {
    private val card = WidgetCard(resources.displayMetrics.density)

    init {
        onButtonPress = actions::press
        onButtonRelease = actions::release
        onButtonCancel = actions::cancel
        onSetLevel = actions::setLevel
        this.icons = icons
    }

    override fun onDraw(canvas: Canvas) {
        if (!hasLayout) {
            card.draw(canvas, width, height)
            card.label(canvas, "Button grid", DashTheme.CPU, width, height)
        }
        super.onDraw(canvas)
    }
}
