package io.github.rickymta.deckstudio.slides

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SwipeDeciderTest {
    private val log = ArrayList<String>()
    private var hold = false
    private lateinit var d: SwipeDecider

    private fun make(): SwipeDecider {
        d = SwipeDecider(SwipeGate(100f), object : SwipeDecider.Effects {
            override fun cancelForSwipe() {
                // intercept is only decided once `swiping` is true: it must still be false here
                log += if (d.swiping) "cancel-after-intercept" else "cancel"
            }
            override fun holdingHold() = hold
        })
        return d
    }

    @Test fun cancelForSwipeRunsBeforeIntercept() {
        val d = make()
        d.down(0f, 0f)
        assertEquals(SwipeDecider.Move.NONE, d.move(50f, 2f))
        assertFalse(d.swiping)
        assertEquals(SwipeDecider.Move.NEXT, d.move(-120f, 3f))
        assertEquals(listOf("cancel"), log)
        assertTrue(d.swiping)
    }

    @Test fun rightSwipeIsPrevious() {
        val d = make()
        d.down(0f, 0f)
        assertEquals(SwipeDecider.Move.PREVIOUS, d.move(120f, 0f))
    }

    @Test fun oneSwipeOneCancelPerGesture() {
        val d = make()
        d.down(0f, 0f)
        d.move(-120f, 0f)
        assertEquals(SwipeDecider.Move.NONE, d.move(-300f, 0f))
        assertEquals(1, log.size)
    }

    @Test fun holdBlocksSwipeAndNeverCancels() {
        val d = make()
        d.down(0f, 0f)
        hold = true
        assertEquals(SwipeDecider.Move.NONE, d.move(-200f, 0f))
        hold = false
        assertEquals(SwipeDecider.Move.NONE, d.move(-300f, 0f)) // still blocked until up
        assertFalse(d.swiping)
        assertTrue(log.isEmpty())
    }

    @Test fun verticalMoveIsNotSwipe() {
        val d = make()
        d.down(0f, 0f)
        assertEquals(SwipeDecider.Move.NONE, d.move(-120f, 300f))
        assertTrue(log.isEmpty())
    }

    @Test fun extraPointerBeforeSwipeIsNotSwallowedAndNotCancelled() {
        val d = make()
        d.down(0f, 0f)
        assertFalse(d.pointerDown())
        assertTrue(log.isEmpty())
    }

    @Test fun pressDuringSwipeIsCancelledAndSwallowed() {
        val d = make()
        d.down(0f, 0f)
        d.move(-120f, 0f)
        assertTrue(d.pointerDown())
        assertEquals(listOf("cancel", "cancel-after-intercept"), log) // second one runs while already swiping
    }

    @Test fun newGestureAfterUpStartsClean() {
        val d = make()
        d.down(0f, 0f); d.move(-120f, 0f); d.up()
        assertFalse(d.swiping)
        d.down(0f, 0f)
        assertEquals(SwipeDecider.Move.NEXT, d.move(-120f, 0f))
    }

    @Test fun lostPrimaryCannotSwipeAnymore() {
        val d = make()
        d.down(0f, 0f)
        d.primaryLost()
        assertEquals(SwipeDecider.Move.NONE, d.move(-300f, 0f))
    }
}
