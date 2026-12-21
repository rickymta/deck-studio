package io.github.rickymta.deckstudio.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TouchTrackerTest {
    private val events = mutableListOf<String>()
    private val t = TouchTracker({ events += "P:$it" }, { events += "R:$it" }, { events += "C:$it" })
    private val modes = mapOf("a" to "tap", "h" to "hold")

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

    @Test fun cancel_for_swipe_sends_cancel_not_release() {
        t.modeOf = { modes[it] }
        t.down(0, "a"); t.cancelForSwipe(); t.up(0)
        assertEquals(listOf("P:a", "C:a"), events)
    }

    @Test fun cancel_for_swipe_keeps_hold_buttons_held() {
        t.modeOf = { modes[it] }
        t.down(0, "h"); t.down(1, "a"); t.cancelForSwipe(); t.up(0)
        assertEquals(listOf("P:h", "P:a", "C:a", "R:h"), events)
    }

    @Test fun holding_hold_detects_mode() {
        assertFalse(t.holdingHold { modes[it] })
        t.down(0, "a")
        assertFalse(t.holdingHold { modes[it] })
        t.down(1, "h")
        assertTrue(t.holdingHold { modes[it] })
        t.up(1)
        assertFalse(t.holdingHold { modes[it] })
    }

    @Test fun cancelAllForLayoutChangeCancelsTapAndReleasesHold() {
        t.modeOf = { modes[it] }
        t.down(0, "a"); t.down(1, "h")
        events.clear()
        t.cancelAllForLayoutChange()
        assertEquals(listOf("C:a", "R:h"), events)
        t.up(0); t.up(1)
        assertEquals(listOf("C:a", "R:h"), events) // nothing left to release
    }

    @Test fun layoutChangeDetection() {
        fun l(page: String, vararg ids: String) = io.github.rickymta.deckstudio.protocol.Layout(
            page, 1, 4,
            ids.mapIndexed { i, id -> io.github.rickymta.deckstudio.protocol.ButtonView(id, i, id, bg = "#000", fg = "#fff") },
        )
        assertTrue(LayoutChange.requiresCancel(null, l("p", "a")).not())
        assertFalse(LayoutChange.requiresCancel(l("p", "a", "b"), l("p", "a", "b")))
        assertTrue(LayoutChange.requiresCancel(l("p", "a", "b"), l("q", "a", "b")))
        assertTrue(LayoutChange.requiresCancel(l("p", "a", "b"), l("p", "a")))
        assertTrue(LayoutChange.requiresCancel(l("p", "a", "b"), l("p", "b", "a")))
    }
}
