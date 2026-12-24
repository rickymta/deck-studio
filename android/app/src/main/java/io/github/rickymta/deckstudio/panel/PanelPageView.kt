package io.github.rickymta.deckstudio.panel

import android.annotation.SuppressLint
import android.content.Context
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import io.github.rickymta.deckstudio.protocol.PanelPage

/** One page: its widgets placed on the [PanelGrid]. Transparent, the pager draws the background. */
@SuppressLint("ViewConstructor") // only ever created in code
class PanelPageView(context: Context, val page: PanelPage, factory: WidgetFactory) : ViewGroup(context) {
    private val density = resources.displayMetrics.density

    /**
     * Fills the page behind the widgets and claims touches in the margins and gaps. A finger resting
     * there then has a touch target of its own and a second finger still reaches a deck button;
     * unclaimed, it would hand the whole gesture to the pager. (Claiming it in the page's own
     * onTouchEvent does not help: a page without a child target gets every later finger itself.)
     */
    private val backdrop = object : View(context) {
        @SuppressLint("ClickableViewAccessibility") // not a click target
        override fun onTouchEvent(event: MotionEvent): Boolean = true
    }

    init {
        addView(backdrop) // first: every widget is above it and gets its touches before it
        for (def in page.widgets) addView(factory.create(context, def))
    }

    /** The children after [backdrop] are the page's widgets in order; they never change. */
    private inline fun eachWidget(width: Int, height: Int, action: (View, PxRect) -> Unit) {
        for ((i, d) in page.widgets.withIndex()) {
            action(getChildAt(i + 1), PanelGrid.rect(d.x, d.y, d.w, d.h, width, height, density))
        }
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val w = MeasureSpec.getSize(widthMeasureSpec)
        val h = MeasureSpec.getSize(heightMeasureSpec)
        setMeasuredDimension(w, h)
        backdrop.measure(
            MeasureSpec.makeMeasureSpec(w, MeasureSpec.EXACTLY),
            MeasureSpec.makeMeasureSpec(h, MeasureSpec.EXACTLY),
        )
        eachWidget(w, h) { child, r ->
            child.measure(
                MeasureSpec.makeMeasureSpec(r.width, MeasureSpec.EXACTLY),
                MeasureSpec.makeMeasureSpec(r.height, MeasureSpec.EXACTLY),
            )
        }
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        backdrop.layout(0, 0, r - l, b - t)
        eachWidget(r - l, b - t) { child, box -> child.layout(box.left, box.top, box.right, box.bottom) }
    }
}
