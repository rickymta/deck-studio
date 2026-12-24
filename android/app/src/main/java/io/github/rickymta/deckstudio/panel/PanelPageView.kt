package io.github.rickymta.deckstudio.panel

import android.annotation.SuppressLint
import android.content.Context
import android.view.View
import android.view.ViewGroup
import io.github.rickymta.deckstudio.protocol.PanelPage

/** One page: its widgets placed on the [PanelGrid]. Transparent, the pager draws the background. */
@SuppressLint("ViewConstructor") // only ever created in code
class PanelPageView(context: Context, val page: PanelPage, factory: WidgetFactory) : ViewGroup(context) {
    private val density = resources.displayMetrics.density

    init {
        for (def in page.widgets) addView(factory.create(context, def))
    }

    /** Children are added in the order of the page's widgets and never change. */
    private inline fun eachWidget(width: Int, height: Int, action: (View, PxRect) -> Unit) {
        for ((i, d) in page.widgets.withIndex()) {
            action(getChildAt(i), PanelGrid.rect(d.x, d.y, d.w, d.h, width, height, density))
        }
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val w = MeasureSpec.getSize(widthMeasureSpec)
        val h = MeasureSpec.getSize(heightMeasureSpec)
        setMeasuredDimension(w, h)
        eachWidget(w, h) { child, r ->
            child.measure(
                MeasureSpec.makeMeasureSpec(r.width, MeasureSpec.EXACTLY),
                MeasureSpec.makeMeasureSpec(r.height, MeasureSpec.EXACTLY),
            )
        }
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        eachWidget(r - l, b - t) { child, box -> child.layout(box.left, box.top, box.right, box.bottom) }
    }
}
