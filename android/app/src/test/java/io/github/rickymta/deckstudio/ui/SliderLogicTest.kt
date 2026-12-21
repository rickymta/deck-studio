package io.github.rickymta.deckstudio.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SliderLogicTest {
    @Test fun valueAtClampsAndRounds() {
        assertEquals(0, SliderLogic.valueAt(50f, 100f, 200f))
        assertEquals(0, SliderLogic.valueAt(100f, 100f, 200f))
        assertEquals(50, SliderLogic.valueAt(200f, 100f, 200f))
        assertEquals(100, SliderLogic.valueAt(300f, 100f, 200f))
        assertEquals(100, SliderLogic.valueAt(900f, 100f, 200f))
        assertEquals(34, SliderLogic.valueAt(168f, 100f, 200f)) // 34 exactly
        assertEquals(1, SliderLogic.valueAt(102.6f, 100f, 200f)) // 1.3 -> 1
        assertEquals(2, SliderLogic.valueAt(103.4f, 100f, 200f)) // 1.7 -> 2
        assertEquals(0, SliderLogic.valueAt(5f, 0f, 0f))
    }

    @Test fun throttleEmitsAt20HzAndFlushesLast() {
        var t = 1000L
        val th = SliderLogic.Throttle(50) { t }
        assertEquals(10, th.offer(10))   // first goes out at once
        t += 10; assertNull(th.offer(11))
        t += 10; assertNull(th.offer(12))
        t += 10; assertNull(th.offer(13))
        t += 30                           // 60 ms since the last emit
        assertEquals(14, th.offer(14))
        assertNull(th.flush())            // nothing pending
        t += 5; assertNull(th.offer(15))
        assertEquals(15, th.flush())      // last value on release
        assertNull(th.flush())
    }

    @Test fun throttleDueEmitsPendingOnceIntervalPassed() {
        var t = 0L
        val th = SliderLogic.Throttle(50) { t }
        th.offer(1); t += 10; th.offer(2)
        assertNull(th.due())
        t += 45
        assertEquals(2, th.due())
        assertNull(th.due())
    }

    @Test fun holdRejectsRemoteWhileDraggingAndForGrace() {
        var t = 0L
        val h = SliderLogic.Hold(1500) { t }
        assertTrue(h.acceptRemote())
        h.dragging()
        t += 10_000
        assertFalse(h.acceptRemote())     // still dragging
        h.released()
        assertFalse(h.acceptRemote())
        t += 1499
        assertFalse(h.acceptRemote())
        t += 1
        assertTrue(h.acceptRemote())
    }
}
