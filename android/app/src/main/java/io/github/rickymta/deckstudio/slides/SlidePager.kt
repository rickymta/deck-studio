package io.github.rickymta.deckstudio.slides

import android.content.Context
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.RadialGradient
import android.graphics.RectF
import android.graphics.Shader
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup

/**
 * Horizontal pager of full-size pages, hand-written (no AndroidX). One finger swipes >= 48 dp
 * switch slide with a short (<= 200 ms) slide animation; nothing animates otherwise.
 * Swipe decisions live in [SwipeDecider]; here the order matters: [onSwipeStart] (the deck grids'
 * cancelForSwipe) runs inside the decision, before onInterceptTouchEvent returns true.
 */
class SlidePager(context: Context) : ViewGroup(context) {
    /** Called when a user swipe begins, before the gesture is intercepted: DeckGroup.cancelForSwipe(). */
    var onSwipeStart: () -> Unit = {}

    /** True while a `mode=hold` button is held: swipes are then blocked. */
    var isHolding: () -> Boolean = { false }

    /** Fired only for user-driven switches (not by [setSlides]). */
    var onSlideChanged: ((String) -> Unit)? = null

    private val density = resources.displayMetrics.density
    private val ids = ArrayList<String>()
    private val views = ArrayList<View>()
    private var index = -1
    private var wanted: String? = null
    private var animToken = 0
    private var placeholderList = false

    private val decider = SwipeDecider(
        SwipeGate(48f * density),
        object : SwipeDecider.Effects {
            override fun cancelForSwipe() = onSwipeStart()
            override fun holdingHold() = isHolding()
        },
    )
    private var primaryId = -1
    private var gestureDownTime = -1L

    private val dotPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val dotRect = RectF()
    private val glowPaint = Paint(Paint.ANTI_ALIAS_FLAG)

    init {
        setWillNotDraw(false)
        setBackgroundColor(DashTheme.BG)
    }

    fun current(): String? = ids.getOrNull(index)

    /** The slide to show again next time: the last one the user picked, else the visible one. */
    fun remembered(): String? = wanted ?: current()

    /** Slide to prefer when it (still) exists; used to restore after restart. */
    fun prefer(id: String?) {
        wanted = id
    }

    /**
     * Replaces the slide list. The same ids with the same views are a no-op; a view that stays in
     * the list stays attached, one that does not is removed.
     * [placeholder] marks a stand-in list shown before the agent's real one (see [SlideChoice]).
     */
    fun setSlides(newIds: List<String>, placeholder: Boolean = false, viewFor: (String) -> View) {
        val newViews = newIds.map(viewFor)
        if (newIds == ids && newViews == views) {
            if (!placeholder) placeholderList = false
            return
        }
        for (old in views) if (old !in newViews) removeView(old)
        for (v in newViews) if (v.parent !== this) addView(v, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        val before = current()
        ids.clear(); ids.addAll(newIds)
        views.clear(); views.addAll(newViews)
        val pick = SlideChoice.pick(wanted, before, ids, placeholderList)
        placeholderList = placeholder
        index = ids.indexOf(pick)
        settle()
        invalidate()
    }

    private fun settle() {
        animToken++
        for ((i, v) in views.withIndex()) {
            v.animate().cancel()
            v.translationX = 0f
            v.setLayerType(LAYER_TYPE_NONE, null)
            v.visibility = if (i == index) VISIBLE else GONE
        }
    }

    private fun goTo(target: Int) {
        if (target !in views.indices || target == index) return
        val dir = if (target > index) 1 else -1
        settle() // an unfinished animation ends instantly
        val old = views[index]
        val incoming = views[target]
        index = target
        wanted = ids[target]
        val token = ++animToken
        val w = width.toFloat()
        incoming.translationX = dir * w
        incoming.visibility = VISIBLE
        old.animate().translationX(-dir * w).setDuration(SLIDE_MS).withLayer().start()
        incoming.animate().translationX(0f).setDuration(SLIDE_MS).withLayer().withEndAction {
            if (token == animToken) settle()
        }.start()
        invalidate() // dots
        onSlideChanged?.invoke(ids[target])
    }

    private fun apply(m: SwipeDecider.Move) {
        when (m) {
            SwipeDecider.Move.NEXT -> goTo(index + 1)
            SwipeDecider.Move.PREVIOUS -> goTo(index - 1)
            SwipeDecider.Move.NONE -> Unit
        }
    }

    private fun begin(ev: MotionEvent) {
        if (ev.downTime == gestureDownTime) return // intercept and onTouchEvent both see the same DOWN
        gestureDownTime = ev.downTime
        primaryId = ev.getPointerId(0)
        decider.down(ev.x, ev.y)
    }

    private fun track(ev: MotionEvent): SwipeDecider.Move {
        val i = ev.findPointerIndex(primaryId)
        if (i < 0) return SwipeDecider.Move.NONE
        return decider.move(ev.getX(i), ev.getY(i))
    }

    private fun pointerUp(ev: MotionEvent) {
        if (ev.getPointerId(ev.actionIndex) == primaryId) decider.primaryLost()
    }

    override fun onInterceptTouchEvent(ev: MotionEvent): Boolean {
        when (ev.actionMasked) {
            MotionEvent.ACTION_DOWN -> begin(ev)
            // POINTER_DOWN never reaches the gate: only the primary pointer drives SwipeGate.
            MotionEvent.ACTION_POINTER_UP -> pointerUp(ev)
            MotionEvent.ACTION_MOVE -> apply(track(ev)) // decider cancels the grid's presses before swiping flips
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> decider.up()
        }
        return decider.swiping
    }

    @Suppress("ClickableViewAccessibility")
    override fun onTouchEvent(ev: MotionEvent): Boolean {
        when (ev.actionMasked) {
            MotionEvent.ACTION_DOWN -> begin(ev)
            MotionEvent.ACTION_POINTER_DOWN -> decider.pointerDown()
            MotionEvent.ACTION_POINTER_UP -> pointerUp(ev)
            MotionEvent.ACTION_MOVE -> apply(track(ev))
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> decider.up()
        }
        return true
    }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val w = MeasureSpec.getSize(widthMeasureSpec)
        val h = MeasureSpec.getSize(heightMeasureSpec)
        setMeasuredDimension(w, h)
        val cw = MeasureSpec.makeMeasureSpec(w, MeasureSpec.EXACTLY)
        val ch = MeasureSpec.makeMeasureSpec(h, MeasureSpec.EXACTLY)
        for (v in views) v.measure(cw, ch)
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        for (v in views) v.layout(0, 0, r - l, b - t)
    }

    /** A very faint light in the upper right corner, as in the desktop preview. */
    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (w == 0 || h == 0) return
        glowPaint.shader = RadialGradient(0f, 0f, 1f, GLOW, GLOW and 0x00FFFFFF, Shader.TileMode.CLAMP).apply {
            setLocalMatrix(Matrix().apply {
                setScale(w * 0.49f, h * 0.63f)
                postTranslate(w * 0.85f, 0f)
            })
        }
    }

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        canvas.drawRect(0f, 0f, width.toFloat(), height.toFloat(), glowPaint)
    }

    override fun dispatchDraw(canvas: Canvas) {
        super.dispatchDraw(canvas)
        val n = ids.size
        if (n < 2) return
        val d = 6f * density
        val gap = 6f * density
        val on = 16f * density
        val total = d * (n - 1) + on + gap * (n - 1)
        var x = (width - total) / 2f
        val cy = height - 8f * density
        for (i in 0 until n) {
            val w = if (i == index) on else d
            dotRect.set(x, cy - d / 2f, x + w, cy + d / 2f)
            dotPaint.color = if (i == index) 0xFFCFD6E6.toInt() else 0xFF3A4152.toInt()
            canvas.drawRoundRect(dotRect, d / 2f, d / 2f, dotPaint)
            x += w + gap
        }
    }

    override fun checkLayoutParams(p: LayoutParams?) = p is LayoutParams
    override fun generateDefaultLayoutParams() = LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT)

    companion object {
        const val SLIDE_MS = 180L
        private const val GLOW = 0x0CFFFFFF
    }
}
