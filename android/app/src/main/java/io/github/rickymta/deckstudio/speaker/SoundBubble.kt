package io.github.rickymta.deckstudio.speaker

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.widget.ImageView
import android.widget.Toast
import io.github.rickymta.deckstudio.R
import io.github.rickymta.deckstudio.net.LinkState
import io.github.rickymta.deckstudio.slides.DashTheme
import kotlin.math.hypot

/**
 * Floats above every page: a tap pauses the computer's sound on this phone or plays it again, a
 * drag moves it to any edge. Left alone it fades, so that what is behind it can be read. Hidden until the speaker has been used once on this phone.
 */
@SuppressLint("ViewConstructor")
class SoundBubble(context: Context, private val onTap: () -> Unit) : ImageView(context) {
    private val density = resources.displayMetrics.density
    private val margin = (MARGIN_DP * density).toInt()
    private val slop = ViewConfiguration.get(context).scaledTouchSlop
    private val prefs = context.getSharedPreferences("deckstudio_bubble", Context.MODE_PRIVATE)
    private var place = BubblePlace.parse(prefs.getString(KEY_PLACE, null))
    private var shown: SpeakerStatus? = null

    /** False when the computer does not run the plugin for it: hidden, except to stop what still plays. */
    var available = true
        set(value) {
            field = value
            showOrHide()
        }

    // The running touch.
    private var downX = 0f
    private var downY = 0f
    private var startX = 0f
    private var startY = 0f
    private var dragging = false

    /** Width and height for the layout. */
    val sizePx = (SIZE_DP * density).toInt()

    init {
        scaleType = ScaleType.CENTER_INSIDE
        val pad = (PADDING_DP * density).toInt()
        setPadding(pad, pad, pad, pad)
        elevation = 6 * density
    }

    fun show(s: SpeakerStatus) {
        val before = shown
        if (s == before) return
        shown = s
        val on = s.state != LinkState.OFF
        if (on && !prefs.getBoolean(KEY_USED, false)) prefs.edit().putBoolean(KEY_USED, true).apply()
        showOrHide()
        setImageResource(if (on) R.drawable.ic_pause else R.drawable.ic_play)
        setColorFilter(if (on) DashTheme.BG else DashTheme.MEDIA)
        background = GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            setColor(if (on) DashTheme.MEDIA else DashTheme.CARD)
            if (!on) setStroke((2 * density).toInt(), DashTheme.MEDIA)
        }
        wake()
        contentDescription = s.button
        // Why it stopped by itself; the bubble has no room for words.
        if (before != null && s.problem != null) Toast.makeText(context, s.problem.text, Toast.LENGTH_LONG).show()
    }

    private fun showOrHide() {
        val on = shown.let { it != null && it.state != LinkState.OFF }
        visibility = if (on || (available && prefs.getBoolean(KEY_USED, false))) View.VISIBLE else View.GONE
    }

    private val fade = Runnable { animate().alpha(FADED).setDuration(FADE_MS).start() }

    /** Fully visible, and faint again after a while without a touch. */
    private fun wake(stay: Boolean = false) {
        removeCallbacks(fade)
        animate().cancel()
        alpha = 1f
        if (!stay) postDelayed(fade, FADE_AFTER_MS)
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        wake()
    }

    override fun onDetachedFromWindow() {
        removeCallbacks(fade)
        super.onDetachedFromWindow()
    }

    /** Call when the parent has been laid out. */
    fun settle(animated: Boolean = false) {
        val parent = parent as? View ?: return
        if (dragging || parent.width == 0) return
        val x = place.left(parent.width, sizePx, margin).toFloat()
        val y = place.top(parent.height, sizePx, margin).toFloat()
        if (animated) {
            animate().x(x).y(y).setDuration(SNAP_MS).start()
        } else {
            this.x = x
            this.y = y
        }
    }

    @SuppressLint("ClickableViewAccessibility") // a tap goes through performClick
    override fun onTouchEvent(event: MotionEvent): Boolean {
        val parent = parent as? View ?: return false
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                wake(stay = true)
                downX = event.rawX
                downY = event.rawY
                startX = x
                startY = y
                dragging = false
            }
            MotionEvent.ACTION_MOVE -> {
                val dx = event.rawX - downX
                val dy = event.rawY - downY
                if (!dragging && hypot(dx, dy) > slop) dragging = true
                if (dragging) {
                    x = (startX + dx).coerceIn(0f, (parent.width - width).coerceAtLeast(0).toFloat())
                    y = (startY + dy).coerceIn(0f, (parent.height - height).coerceAtLeast(0).toFloat())
                }
            }
            MotionEvent.ACTION_UP -> if (dragging) drop(parent) else performClick()
            MotionEvent.ACTION_CANCEL -> if (dragging) drop(parent) else {
                wake()
                settle()
            }
        }
        return true
    }

    override fun performClick(): Boolean {
        super.performClick()
        wake()
        onTap()
        settle() // a down may have stopped it on its way
        return true
    }

    private fun drop(parent: View) {
        dragging = false
        place = BubblePlace.near(x, y, parent.width, parent.height, sizePx, margin)
        prefs.edit().putString(KEY_PLACE, place.toString()).apply()
        wake()
        settle(animated = true)
    }

    private companion object {
        const val SIZE_DP = 52
        const val PADDING_DP = 13
        const val MARGIN_DP = 8
        const val SNAP_MS = 180L
        const val FADE_AFTER_MS = 2500L
        const val FADE_MS = 400L
        const val FADED = 0.2f
        const val KEY_PLACE = "place"
        const val KEY_USED = "used"
    }
}
