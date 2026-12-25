package io.github.rickymta.deckstudio.speaker

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.drawable.GradientDrawable
import android.view.MotionEvent
import android.view.View
import android.widget.ImageView
import android.widget.Toast
import io.github.rickymta.deckstudio.R
import io.github.rickymta.deckstudio.net.LinkState
import io.github.rickymta.deckstudio.slides.DashTheme
import io.github.rickymta.deckstudio.ui.BubblePlace
import io.github.rickymta.deckstudio.ui.EdgeFloat

/**
 * Floats above every page: a tap pauses the computer's sound on this phone or plays it again.
 * Hidden until the speaker has been used once on this phone.
 */
@SuppressLint("ViewConstructor")
class SoundBubble(context: Context, private val onTap: () -> Unit) : ImageView(context) {
    private val density = resources.displayMetrics.density
    private val prefs = context.getSharedPreferences(EdgeFloat.PREFS, Context.MODE_PRIVATE)
    private var shown: SpeakerStatus? = null

    val float = EdgeFloat(this, "place", BubblePlace(BubblePlace.Edge.RIGHT, 0.5f))

    /** False when the computer does not run the plugin for it: hidden, except to stop what still plays. */
    var available = true
        set(value) {
            field = value
            showOrHide()
        }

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
        float.wake()
        contentDescription = s.button
        // Why it stopped by itself; the bubble has no room for words.
        if (before != null && s.problem != null) Toast.makeText(context, s.problem.text, Toast.LENGTH_LONG).show()
    }

    private fun showOrHide() {
        val on = shown.let { it != null && it.state != LinkState.OFF }
        visibility = if (on || (available && prefs.getBoolean(KEY_USED, false))) View.VISIBLE else View.GONE
    }

    @SuppressLint("ClickableViewAccessibility") // a tap goes through performClick
    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (!float.onTouch(event) && event.actionMasked == MotionEvent.ACTION_UP) performClick()
        return true
    }

    override fun performClick(): Boolean {
        super.performClick()
        onTap()
        return true
    }

    private companion object {
        const val SIZE_DP = 52
        const val PADDING_DP = 13
        const val KEY_USED = "used"
    }
}
