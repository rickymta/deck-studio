package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashTheme

/** An empty card with the type's name: what a widget type unknown to this app version looks like. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class PlaceholderWidget(context: Context, def: WidgetDef, data: PanelData) : WidgetView(context, def, data) {
    override fun onDraw(canvas: Canvas) {
        drawCard(canvas)
        label(canvas, def.type, DashTheme.MUTED)
    }
}
