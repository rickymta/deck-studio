package io.github.rickymta.deckstudio.ui

import org.junit.Assert.assertEquals
import org.junit.Test

class TouchTrackerTest {
    private val events = mutableListOf<String>()
    private val t = TouchTracker({ events += "P:$it" }, { events += "R:$it" })

    @Test fun downUp() {
        t.down(0, "a"); t.up(0)
        assertEquals(listOf("P:a", "R:a"), events)
    }

    @Test fun downOnGapDoesNothing() {
        t.down(0, null); t.up(0)
        assertEquals(emptyList<String>(), events)
    }

    @Test fun twoFingersTwoButtons() {
        t.down(0, "a"); t.down(1, "b"); t.up(0); t.up(1)
        assertEquals(listOf("P:a", "P:b", "R:a", "R:b"), events)
    }

    @Test fun secondFingerOnHeldButton() {
        t.down(0, "a"); t.down(1, "a"); t.up(1); t.up(0)
        assertEquals(listOf("P:a", "R:a"), events)
    }

    @Test fun cancelAllReleasesInOrder() {
        t.down(0, "a"); t.down(1, "b"); t.cancelAll(); t.up(0)
        assertEquals(listOf("P:a", "P:b", "R:a", "R:b"), events)
    }

    @Test fun downOnSamePointerReleasesStaleButton() {
        t.down(0, "a"); t.down(0, "b"); t.up(0)
        assertEquals(listOf("P:a", "R:a", "P:b", "R:b"), events)
    }
}
