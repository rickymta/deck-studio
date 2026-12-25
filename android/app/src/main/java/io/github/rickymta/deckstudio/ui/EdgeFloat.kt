package io.github.rickymta.deckstudio.ui

import android.content.Context
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import kotlin.math.hypot

/**
 * Lets [view] float above every page at an edge of its parent: a drag moves it to any other place
 * there, and left alone it fades, so that what is behind it can be read.
 */
class EdgeFloat(private val view: View, private val key: String, default: BubblePlace) {
    private val margin = (MARGIN_DP * view.resources.displayMetrics.density).toInt()
    private val slop = ViewConfiguration.get(view.context).scaledTouchSlop
    private val prefs = view.context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
    private var place = BubblePlace.parse(prefs.getString(key, null), default)

    /** False: always fully visible. */
    var fades = true
        set(value) {
            field = value
            wake()
        }

    // The running touch.
    private var downX = 0f
    private var downY = 0f
    private var startX = 0f
    private var startY = 0f
    private var dragging = false

    private val fade = Runnable { view.animate().alpha(FADED).setDuration(FADE_MS).start() }

    init {
        view.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(v: View) = wake()
            override fun onViewDetachedFromWindow(v: View) {
                view.removeCallbacks(fade)
            }
        })
    }

    /** Fully visible, and faint again after a while without a touch. */
    fun wake() = wake(stay = false)

    private fun wake(stay: Boolean) {
        view.removeCallbacks(fade)
        view.animate().cancel()
        view.alpha = 1f
        if (fades && !stay) view.postDelayed(fade, FADE_AFTER_MS)
    }

    /** Puts it where it belongs; call when it or its parent has been laid out. */
    fun settle(animated: Boolean = false) {
        val parent = view.parent as? View ?: return
        if (dragging || parent.width == 0 || view.width == 0) return
        val x = place.left(parent.width, view.width, margin).toFloat()
        val y = place.top(parent.height, view.height, margin).toFloat()
        if (animated) {
            view.animate().x(x).y(y).setDuration(SNAP_MS).start()
        } else {
            view.x = x
            view.y = y
        }
    }

    /** Takes every event of a touch; true while, and at the end of, a drag. */
    fun onTouch(event: MotionEvent): Boolean {
        val parent = view.parent as? View ?: return false
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                wake(stay = true)
                downX = event.rawX
                downY = event.rawY
                startX = view.x
                startY = view.y
                dragging = false
            }
            MotionEvent.ACTION_MOVE -> {
                val dx = event.rawX - downX
                val dy = event.rawY - downY
                if (!dragging && hypot(dx, dy) > slop) dragging = true
                if (dragging) {
                    view.x = (startX + dx).coerceIn(0f, (parent.width - view.width).coerceAtLeast(0).toFloat())
                    view.y = (startY + dy).coerceIn(0f, (parent.height - view.height).coerceAtLeast(0).toFloat())
                }
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                wake()
                if (!dragging) {
                    settle() // the down may have stopped it on its way
                    return false
                }
                dragging = false
                place = BubblePlace.near(view.x, view.y, parent.width, parent.height, view.width, view.height, margin)
                prefs.edit().putString(key, place.toString()).apply()
                settle(animated = true)
                return true
            }
        }
        return dragging
    }

    companion object {
        const val PREFS = "deckstudio_bubble"
        private const val MARGIN_DP = 8
        private const val SNAP_MS = 180L
        private const val FADE_AFTER_MS = 2500L
        private const val FADE_MS = 400L
        private const val FADED = 0.2f
    }
}
