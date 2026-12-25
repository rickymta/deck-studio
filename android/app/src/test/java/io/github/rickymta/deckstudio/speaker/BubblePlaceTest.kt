package io.github.rickymta.deckstudio.speaker

import io.github.rickymta.deckstudio.speaker.BubblePlace.Edge
import org.junit.Assert.assertEquals
import org.junit.Test

class BubblePlaceTest {
    private fun near(left: Float, top: Float) = BubblePlace.near(left, top, 1000, 520, size = 100, margin = 10)
    private fun BubblePlace.spot() = left(1000, 100, 10) to top(520, 100, 10)

    @Test fun itRestsAtTheNearestEdgeAndKeepsItsSpotAlongIt() {
        assertEquals(BubblePlace(Edge.LEFT, 0.25f), near(60f, 110f))
        assertEquals(10 to 110, near(60f, 110f).spot())
        assertEquals(890 to 110, near(840f, 110f).spot())
        assertEquals(BubblePlace(Edge.TOP, 0.5f), near(450f, 90f))
        assertEquals(450 to 10, near(450f, 90f).spot())
        assertEquals(450 to 410, near(450f, 330f).spot())
    }

    @Test fun itNeverLeavesTheScreen() {
        assertEquals(10 to 10, near(0f, 0f).spot())
        assertEquals(890 to 410, near(900f, 420f).spot())
        assertEquals(10, BubblePlace.DEFAULT.top(50, 100, 10)) // no room at all yet
    }

    @Test fun theSpotIsRemembered() {
        for (edge in Edge.entries) {
            val p = BubblePlace(edge, 0.3f)
            assertEquals(p, BubblePlace.parse(p.toString()))
        }
        for (bad in listOf(null, "", "R", "Rx", "R2.0", "RNaN", "X0.5")) {
            assertEquals(BubblePlace.DEFAULT, BubblePlace.parse(bad))
        }
    }
}
