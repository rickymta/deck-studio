package io.github.rickymta.deckstudio.slides

import io.github.rickymta.deckstudio.slides.SwipeGate.Result
import org.junit.Assert.assertEquals
import org.junit.Test

class SwipeGateTest {
    private val g = SwipeGate(100f)

    @Test fun small_move_is_none() {
        g.down(500f, 500f)
        assertEquals(Result.NONE, g.move(450f, 505f, false))
        assertEquals(Result.NONE, g.up())
    }

    @Test fun horizontal_past_threshold_is_swipe() {
        g.down(500f, 500f)
        assertEquals(Result.SWIPE_LEFT, g.move(400f, 510f, false))
    }

    @Test fun vertical_dominant_is_none() {
        g.down(500f, 500f)
        assertEquals(Result.NONE, g.move(390f, 300f, false)) // |dx|=110 but |dy|=200
    }

    @Test fun hold_active_blocks_whole_gesture() {
        g.down(500f, 500f)
        assertEquals(Result.BLOCKED, g.move(480f, 500f, true))
        // even if the hold ends mid-gesture, this gesture never becomes a swipe
        assertEquals(Result.BLOCKED, g.move(200f, 500f, false))
        assertEquals(Result.BLOCKED, g.up())
        g.down(500f, 500f)
        assertEquals(Result.SWIPE_LEFT, g.move(300f, 500f, false)) // next gesture is fresh
    }

    @Test fun direction_sign() {
        g.down(500f, 500f)
        assertEquals(Result.SWIPE_RIGHT, g.move(600f, 500f, false))
        g.up()
        g.down(500f, 500f)
        assertEquals(Result.SWIPE_LEFT, g.move(400f, 500f, false))
    }
}
