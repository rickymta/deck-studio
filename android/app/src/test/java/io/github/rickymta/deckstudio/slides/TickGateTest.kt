package io.github.rickymta.deckstudio.slides

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TickGateTest {
    @Test fun runsOnlyWhenAttachedAndResumed() {
        val g = TickGate()
        assertFalse(g.resumed(true)) // resumed but not attached (the API 21-23 leak)
        assertTrue(g.attached(true))
        assertFalse(g.resumed(false))
        assertFalse(g.attached(false))
        assertFalse(g.attached(true)) // attached while paused must not start
        assertTrue(g.resumed(true))
        assertFalse(g.attached(false))
    }
}
