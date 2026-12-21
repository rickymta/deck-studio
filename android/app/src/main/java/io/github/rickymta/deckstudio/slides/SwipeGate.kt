package io.github.rickymta.deckstudio.slides

import kotlin.math.abs

/**
 * Decides whether a one-finger gesture is a horizontal slide swipe. Pure: feed it down/move/up.
 * A gesture is a swipe once |dx| >= threshold and |dx| > |dy|. While [move] is told a hold
 * button is active the whole gesture is BLOCKED and can never become a swipe.
 * Negative dx is SWIPE_LEFT (towards the next slide).
 */
class SwipeGate(private val thresholdPx: Float) {
    enum class Result { NONE, SWIPE_LEFT, SWIPE_RIGHT, BLOCKED }

    private var downX = 0f
    private var downY = 0f
    private var active = false
    private var blocked = false
    private var fired = false

    fun down(x: Float, y: Float) {
        downX = x; downY = y
        active = true; blocked = false; fired = false
    }

    fun move(x: Float, y: Float, holdActive: Boolean): Result {
        if (!active) return Result.NONE
        if (holdActive) blocked = true
        if (blocked) return Result.BLOCKED
        if (fired) return Result.NONE // one swipe per gesture
        val dx = x - downX
        val dy = y - downY
        if (abs(dx) >= thresholdPx && abs(dx) > abs(dy)) {
            fired = true
            return if (dx < 0) Result.SWIPE_LEFT else Result.SWIPE_RIGHT
        }
        return Result.NONE
    }

    fun up(): Result {
        val r = if (blocked && active) Result.BLOCKED else Result.NONE
        reset()
        return r
    }

    fun reset() {
        active = false; blocked = false; fired = false
    }
}
