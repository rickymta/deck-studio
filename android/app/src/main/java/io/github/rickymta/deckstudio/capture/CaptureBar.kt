package io.github.rickymta.deckstudio.capture

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import io.github.rickymta.deckstudio.net.LinkState
import io.github.rickymta.deckstudio.slides.DashTheme
import io.github.rickymta.deckstudio.ui.BubblePlace
import io.github.rickymta.deckstudio.ui.EdgeFloat

/**
 * Floats above every page. Off: a round button that sends the camera or the microphone to the
 * computer. On: a bar that never fades and says so, with Stop.
 */
@SuppressLint("ViewConstructor")
open class CaptureBar<S : CaptureStatus>(
    context: Context,
    image: Int,
    private val startLabel: String,
    stopLabel: String,
    placeKey: String,
    place: BubblePlace,
    private val control: CaptureControl<S>,
    private val onStart: () -> Unit,
) : LinearLayout(context) {
    private val density = resources.displayMetrics.density
    private var shown: S? = null
    private val on get() = shown.let { it != null && it.state != LinkState.OFF }

    val float = EdgeFloat(this, placeKey, place)

    /** Whether the computer runs the plugin for it. */
    var available = false
        set(value) {
            field = value
            showOrHide()
        }

    private val icon = ImageView(context).apply {
        scaleType = ImageView.ScaleType.CENTER_INSIDE
        setImageResource(image)
    }
    private val text = TextView(context).apply {
        setTextColor(DashTheme.TEXT)
        textSize = 14f
        typeface = Typeface.DEFAULT_BOLD
        maxLines = 1
    }
    private val stop = TextView(context).apply {
        text = "Stop"
        setTextColor(DashTheme.TEXT)
        textSize = 14f
        typeface = Typeface.DEFAULT_BOLD
        gravity = Gravity.CENTER
        setPadding(dp(18), 0, dp(18), 0)
        background = button(RED)
        contentDescription = stopLabel
        setOnClickListener { control.stop() }
    }

    init {
        gravity = Gravity.CENTER_VERTICAL
        elevation = 6 * density
        addView(icon, LayoutParams(dp(SIZE_DP), dp(SIZE_DP)))
        addView(text, LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        addView(stop, LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(BUTTON_DP)).apply {
            leftMargin = dp(8)
            rightMargin = dp(4)
        })
        addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> float.settle() }
        showOrHide()
    }

    /** Another button in front of Stop. */
    protected fun addButton(image: Int, label: String, onTap: () -> Unit): View {
        val v = ImageView(context).apply {
            scaleType = ImageView.ScaleType.CENTER_INSIDE
            setImageResource(image)
            setColorFilter(DashTheme.TEXT)
            background = button(DashTheme.LINE)
            contentDescription = label
            setOnClickListener { onTap() }
        }
        addView(v, indexOfChild(stop), LayoutParams(dp(BUTTON_DP), dp(BUTTON_DP)).apply { leftMargin = dp(12) })
        return v
    }

    open fun show(s: S) {
        val before = shown
        if (s == before) return
        shown = s
        text.text = s.text
        text.visibility = if (on) View.VISIBLE else View.GONE
        stop.visibility = text.visibility
        icon.setColorFilter(if (on) RED else DashTheme.TEXT)
        background = GradientDrawable().apply {
            setColor(DashTheme.CARD)
            setStroke(dp(2), if (on) RED else DashTheme.MUTED)
            cornerRadius = dp(SIZE_DP) / 2f
        }
        contentDescription = if (on) s.text else startLabel
        float.fades = !on
        showOrHide()
        // Why it stopped by itself: the text is gone with the bar.
        if (before != null) s.problemText?.let { Toast.makeText(context, it, Toast.LENGTH_LONG).show() }
    }

    private fun showOrHide() {
        visibility = if (on || available) View.VISIBLE else View.GONE
    }

    /** A drag may start on a button. */
    override fun onInterceptTouchEvent(event: MotionEvent): Boolean = float.onTouch(event)

    @SuppressLint("ClickableViewAccessibility") // a tap goes through performClick
    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) return true // seen above
        if (!float.onTouch(event) && event.actionMasked == MotionEvent.ACTION_UP) performClick()
        return true
    }

    override fun performClick(): Boolean {
        super.performClick()
        if (!on) onStart()
        return true
    }

    private fun button(color: Int) = RippleDrawable(
        ColorStateList.valueOf(DashTheme.MUTED),
        GradientDrawable().apply {
            setColor(color)
            cornerRadius = dp(BUTTON_DP) / 2f
        },
        null,
    )

    private fun dp(v: Int) = (v * density).toInt()

    private companion object {
        const val SIZE_DP = 52
        const val BUTTON_DP = 44
        const val RED = 0xFFD92D3A.toInt()
    }
}
