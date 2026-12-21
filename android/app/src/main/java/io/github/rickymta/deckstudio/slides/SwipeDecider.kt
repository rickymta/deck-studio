package io.github.rickymta.deckstudio.slides

/**
 * Pure interception logic of the SlidePager. Order of effects is the point: when a gesture
 * becomes a swipe, [Effects.cancelForSwipe] runs FIRST, and only then does [swiping] turn true
 * (which is what makes the pager return true from onInterceptTouchEvent). Intercepting makes
 * Android send ACTION_CANCEL to the grid, whose cancelAll() would send `release` (a tap): the
 * held buttons must already be forgotten (cancelled) by then.
 * Only the primary pointer is fed in: call [down] for ACTION_DOWN only, never for POINTER_DOWN.
 */
class SwipeDecider(private val gate: SwipeGate, private val effects: Effects) {
    interface Effects {
        fun cancelForSwipe()
        fun holdingHold(): Boolean
    }

    enum class Move { NONE, NEXT, PREVIOUS }

    /** True once the gesture is a swipe: the pager must intercept and consume the rest of it. */
    var swiping = false
        private set

    fun down(x: Float, y: Float) {
        swiping = false
        gate.down(x, y)
    }

    /** A further finger touched down. Returns true if the pager must swallow it (gesture already a swipe). */
    fun pointerDown(): Boolean {
        if (!swiping) return false
        effects.cancelForSwipe() // a press that slipped in must be cancelled too, never released
        return true
    }

    fun move(x: Float, y: Float): Move {
        if (swiping) return Move.NONE
        return when (gate.move(x, y, effects.holdingHold())) {
            SwipeGate.Result.SWIPE_LEFT -> begin(Move.NEXT)
            SwipeGate.Result.SWIPE_RIGHT -> begin(Move.PREVIOUS)
            else -> Move.NONE
        }
    }

    private fun begin(m: Move): Move {
        effects.cancelForSwipe() // before swiping flips: the caller intercepts only afterwards
        swiping = true
        return m
    }

    /** The primary finger is gone while others remain: this gesture can no longer become a swipe. */
    fun primaryLost() {
        if (!swiping) gate.reset()
    }

    fun up() {
        gate.up()
        swiping = false
    }
}
