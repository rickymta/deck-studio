package io.github.rickymta.deckstudio.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TouchTrackerTest {
    private val events = mutableListOf<String>()
    private var clock = 0L
    private val t = TouchTracker({ events += "P:$it" }, { events += "R:$it" }, { events += "C:$it" }, now = { clock }, onConfirmReady = { events += "READY:$it" })
    private val modes = mapOf("a" to "tap", "h" to "hold", "c" to "confirm")

    @Test fun confirmShortPressSendsCancel() {
        t.modeOf = { modes[it] }
        t.down(0, "c"); clock = 1649; t.up(0)
        assertEquals(listOf("P:c", "C:c"), events)
    }

    @Test fun confirmLongPressSendsRelease() {
        t.modeOf = { modes[it] }
        t.down(0, "c"); clock = 1650; t.up(0)
        assertEquals(listOf("P:c", "R:c"), events)
    }

    @Test fun confirmReadyFiresOnceAtThreshold() {
        t.modeOf = { modes[it] }
        t.down(0, "c")
        clock = 1100; t.tick()
        assertEquals(0.6666f, t.confirmProgress("c"), 0.001f)
        assertTrue(t.confirmAnimating())
        clock = 1650; t.tick(); t.tick()
        assertFalse(t.confirmAnimating())
        assertEquals(listOf("P:c", "READY:c"), events)
        assertEquals(1f, t.confirmProgress("c"), 0f)
        assertTrue(t.holdingBlocksSwipe { modes[it] })
    }

    @Test fun confirmPressStampedAfterPressSent() {
        t.modeOf = { modes[it] }
        var stampedWhenPressed = -1f
        val t2 = TouchTracker({ stampedWhenPressed = -2f }, {}, {}, now = { clock })
        t2.modeOf = { modes[it] }
        t2.down(0, "c")
        assertEquals(-2f, stampedWhenPressed, 0f)
    }

    @Test fun layoutChangeCancelsConfirmAndForgets() {
        t.modeOf = { modes[it] }
        t.down(0, "c"); clock = 5000
        t.cancelAllForLayoutChange()
        assertEquals(listOf("P:c", "C:c"), events)
        assertFalse(t.confirming())
    }

    @Test fun upForgetsEvenIfModeChanged() {
        var m: String? = "confirm"
        t.modeOf = { m }
        t.down(0, "c"); m = "tap"; t.up(0)
        assertFalse(t.confirming())
    }

    @Test fun confirmWithOtherButtonMultiTouch() {
        t.modeOf = { modes[it] }
        t.down(0, "c"); t.down(1, "a"); clock = 100
        t.up(1)
        clock = 1650; t.up(0)
        assertEquals(listOf("P:c", "P:a", "R:a", "R:c"), events)
    }

    @Test fun buttonModeDecoding() {
        val j = kotlinx.serialization.json.Json
        val s = io.github.rickymta.deckstudio.protocol.ButtonModeSerializer
        assertEquals("confirm", j.decodeFromString(s, "\"confirm\""))
        assertEquals("tap", j.decodeFromString(s, "\"bogus\""))
    }

    @Test fun confirmCancelAllAndSwipeNeverRelease() {
        t.modeOf = { modes[it] }
        t.down(0, "c"); clock = 2000; t.cancelAll()
        assertEquals(listOf("P:c", "C:c"), events)
        events.clear()
        t.down(0, "c"); clock = 4000; t.cancelForSwipe()
        assertEquals(listOf("P:c", "C:c"), events)
    }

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
        assertFalse(t.holdingBlocksSwipe { modes[it] })
        t.down(0, "a")
        assertFalse(t.holdingBlocksSwipe { modes[it] })
        t.down(1, "h")
        assertTrue(t.holdingBlocksSwipe { modes[it] })
        t.up(1)
        assertFalse(t.holdingBlocksSwipe { modes[it] })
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

    // --- slider overlay (SliderController) ---

    private class Rig {
        var now = 0L
        val sent = mutableListOf<String>()
        var changes = 0
        val c = SliderController(
            now = { now },
            send = { id, v -> sent += "$id=$v" },
            onChange = { changes++ },
            touchSlop = 8f,
        )
        val row = Box(10f, 100f, 210f, 150f) // 200 px wide, valueAt(x) = (x-10)/2 %
    }

    @Test fun sliderDragBlocksSlideSwipe() {
        val r = Rig()
        assertFalse(r.c.dragging())
        r.c.open("vol", r.row, 50, pointer = 0)
        assertTrue(r.c.dragging())            // the opening finger is still down: swipes blocked
        r.c.move(0, 110f, 120f)
        assertTrue(r.c.dragging())
        r.c.up(0)
        assertFalse(r.c.dragging())
        assertEquals(listOf("vol=50"), r.sent) // move to x=110 -> 50
    }

    @Test fun openingFingerIgnoresMovesWithinTouchSlop() {
        val r = Rig()
        r.c.open("vol", r.row, 50, pointer = 0, x = 100f)
        r.c.move(0, 101f, 120f); r.c.move(0, 98f, 120f)
        assertEquals(emptyList<String>(), r.sent)
        r.c.move(0, 120f, 120f) // > 8 px away
        assertEquals(listOf("vol=55"), r.sent)
    }

    @Test fun routeDownUnavailableTapStillPressesUnavailableSliderDoesNothing() {
        fun b(mode: String, un: Boolean) = io.github.rickymta.deckstudio.protocol.ButtonView("a", 0, "a", bg = "#000", fg = "#fff", mode = mode, unavailable = un)
        assertEquals(TouchRouting.Route.PRESS, TouchRouting.routeDown(b("tap", true)))
        assertEquals(TouchRouting.Route.PRESS, TouchRouting.routeDown(b("hold", true)))
        assertEquals(TouchRouting.Route.NONE, TouchRouting.routeDown(b("slider", true)))
        assertEquals(TouchRouting.Route.SLIDER, TouchRouting.routeDown(b("slider", false)))
        assertEquals(TouchRouting.Route.NONE, TouchRouting.routeDown(null))
    }

    @Test fun remoteLevelRefreshesOpenOverlayOnlyWhenAccepted() {
        val r = Rig()
        r.c.open("vol", r.row, 50, pointer = 0, x = 100f)
        r.c.remoteLevel("vol", 20)
        assertEquals(50, r.c.level)  // finger down
        r.c.up(0)
        r.c.remoteLevel("vol", 20)
        assertEquals(50, r.c.level)  // grace
        r.now += 1500
        r.c.remoteLevel("vol", 20)
        assertEquals(20, r.c.level)
    }

    @Test fun tapWithoutMoveOnlyOpens() {
        val r = Rig()
        r.c.open("vol", r.row, 70, pointer = 0)
        r.c.up(0)
        assertTrue(r.c.isOpen())
        assertEquals(emptyList<String>(), r.sent)
    }

    @Test fun touchOutsideOpenSliderRowClosesWithoutPress() {
        val r = Rig()
        r.c.open("vol", r.row, 50, pointer = 0)
        r.c.up(0)
        assertEquals(SliderController.Down.CONSUMED, r.c.down(1, 100f, 400f)) // outside the row
        assertFalse(r.c.isOpen())
        assertEquals(emptyList<String>(), r.sent)
        assertEquals(SliderController.Down.NOT_OPEN, r.c.down(2, 100f, 120f))
    }

    @Test fun touchInsideOpenRowSetsAbsoluteValueAndFlushesOnRelease() {
        val r = Rig()
        r.c.open("vol", r.row, 50, pointer = 0)
        r.c.up(0)
        assertEquals(SliderController.Down.CONSUMED, r.c.down(1, 110f, 120f))
        assertEquals(listOf("vol=50"), r.sent)
        r.now += 10
        r.c.move(1, 150f, 120f)   // throttled, pending 70
        assertEquals(listOf("vol=50"), r.sent)
        r.c.up(1)
        assertEquals(listOf("vol=50", "vol=70"), r.sent)
    }

    @Test fun autoClosesAfterIdleButNotWhileDragging() {
        val r = Rig()
        r.c.open("vol", r.row, 50, pointer = 0)
        r.now += 5000
        r.c.tick()
        assertTrue(r.c.isOpen())        // finger still down
        r.c.up(0)
        r.now += 1499; r.c.tick()
        assertTrue(r.c.isOpen())
        r.now += 1; r.c.tick()
        assertFalse(r.c.isOpen())
    }

    @Test fun layoutChangeFlushesAndCloses() {
        val r = Rig()
        r.c.open("vol", r.row, 50, pointer = 0)
        r.c.move(0, 110f, 120f)  // emits 50
        r.now += 5
        r.c.move(0, 190f, 120f)  // pending 90
        r.c.layoutChanged()
        assertEquals(listOf("vol=50", "vol=90"), r.sent)
        assertFalse(r.c.isOpen())
        assertFalse(r.c.dragging())
    }

    @Test fun remoteLevelRejectedWhileDraggingAndGraceAfterRelease() {
        val r = Rig()
        assertTrue(r.c.acceptRemote("vol"))
        r.c.open("vol", r.row, 50, pointer = 0)
        assertFalse(r.c.acceptRemote("vol"))
        assertTrue(r.c.acceptRemote("other"))
        r.c.up(0)
        assertFalse(r.c.acceptRemote("vol"))
        r.now += 1500
        assertTrue(r.c.acceptRemote("vol"))
    }
}
