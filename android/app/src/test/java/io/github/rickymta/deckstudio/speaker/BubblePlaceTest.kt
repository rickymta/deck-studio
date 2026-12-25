package io.github.rickymta.deckstudio.speaker

import org.junit.Assert.assertEquals
import org.junit.Test

class BubblePlaceTest {
    private fun near(left: Float, top: Float) = BubblePlace.near(left, top, 1000, 520, size = 100, margin = 10)

    @Test fun itRestsAtTheNearerSideAtTheSameHeight() {
        assertEquals(BubblePlace(false, 0.25f), near(449f, 110f))
        assertEquals(BubblePlace(true, 0.25f), near(450f, 110f))
        val p = near(450f, 110f)
        assertEquals(890, p.left(1000, 100, 10))
        assertEquals(110, p.top(520, 100, 10))
        assertEquals(10, near(0f, 0f).left(1000, 100, 10))
    }

    @Test fun itNeverLeavesTheScreen() {
        assertEquals(10, near(0f, -80f).top(520, 100, 10))
        assertEquals(410, near(0f, 900f).top(520, 100, 10))
        assertEquals(10, BubblePlace.DEFAULT.top(50, 100, 10)) // no room at all yet
    }

    @Test fun theSpotIsRemembered() {
        val p = BubblePlace(false, 0.3f)
        assertEquals(p, BubblePlace.parse(p.toString()))
        for (bad in listOf(null, "", "R", "Rx", "R2.0", "RNaN")) assertEquals(BubblePlace.DEFAULT, BubblePlace.parse(bad))
    }
}
