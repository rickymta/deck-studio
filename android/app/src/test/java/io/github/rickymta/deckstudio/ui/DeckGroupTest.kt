package io.github.rickymta.deckstudio.ui

import io.github.rickymta.deckstudio.protocol.ButtonState
import io.github.rickymta.deckstudio.protocol.ButtonView
import io.github.rickymta.deckstudio.protocol.Layout
import io.github.rickymta.deckstudio.protocol.State
import io.github.rickymta.deckstudio.slides.SwipeDecider
import io.github.rickymta.deckstudio.slides.SwipeGate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class DeckGroupTest {
    /** Records what reaches it; touches go through the real [TouchTracker] and [SliderController]. */
    private class FakeDeck : DeckHandle {
        val log = ArrayList<String>()
        val modes = HashMap<String, String>()
        var shown: Layout? = null
        val tracker = TouchTracker({ log += "press $it" }, { log += "release $it" }, { log += "cancel $it" })
            .also { it.modeOf = modes::get }
        val slider = SliderController(now = { 0L }, send = { _, _ -> }, onChange = {})

        override fun setLayout(m: Layout) { shown = m }
        override fun applyState(m: State) { shown = shown?.let { StateMerge.apply(it, m) { true } } }
        override fun cancelForSwipe() = tracker.cancelForSwipe()
        override fun cancelAll() {
            tracker.cancelAll()
            slider.cancelTouch()
        }
        override fun holdingBlocksSwipe() = tracker.holdingBlocksSwipe(modes::get) || slider.dragging()

        fun press(id: String, mode: String, pointer: Int = 0) {
            modes[id] = mode
            tracker.down(pointer, id)
            log.clear()
        }
    }

    private val a = FakeDeck()
    private val b = FakeDeck()
    private val group = DeckGroup<FakeDeck>().apply { add(a); add(b) }

    private fun layout(level: Int) = Layout(
        "home", 1, 1,
        listOf(ButtonView(id = "vol", slot = 0, label = "Vol", bg = "#000000", fg = "#FFFFFF", mode = "slider", level = level)),
    )

    @Test fun swipe_rules_reach_every_deck_view() {
        a.press("x", "tap")
        b.press("y", "tap")
        assertFalse(group.holdingBlocksSwipe())
        group.cancelForSwipe()
        assertEquals(listOf("cancel x"), a.log)
        assertEquals(listOf("cancel y"), b.log)

        b.press("ctrl", "hold")
        assertTrue(group.holdingBlocksSwipe())
    }

    @Test fun a_hold_on_any_deck_stops_the_pagers_swipe() {
        val decider = SwipeDecider(SwipeGate(48f), object : SwipeDecider.Effects {
            override fun cancelForSwipe() = group.cancelForSwipe()
            override fun holdingHold() = group.holdingBlocksSwipe()
        })
        b.press("ctrl", "hold")
        decider.down(300f, 0f)
        assertEquals(SwipeDecider.Move.NONE, decider.move(100f, 0f))
        assertTrue(b.log.isEmpty())
        group.cancelAll()
        decider.down(300f, 0f)
        assertEquals(SwipeDecider.Move.NEXT, decider.move(100f, 0f))
    }

    @Test fun a_slider_drag_on_any_deck_blocks_the_swipe_until_the_finger_lifts() {
        b.slider.open("vol", Box(0f, 0f, 100f, 50f), currentLevel = 10, pointer = 3)
        assertTrue(group.holdingBlocksSwipe())
        b.slider.up(3)
        assertFalse(group.holdingBlocksSwipe()) // still open, but no finger drags it

        b.slider.down(4, 50f, 10f)
        assertTrue(group.holdingBlocksSwipe())
        group.cancelAll()
        assertFalse(group.holdingBlocksSwipe())
    }

    @Test fun cancel_all_reaches_every_deck() {
        a.press("x", "hold")
        b.press("y", "hold")
        group.cancelAll()
        assertEquals(listOf("release x"), a.log)
        assertEquals(listOf("release y"), b.log)
        assertFalse(group.holdingBlocksSwipe())
    }

    @Test fun retired_decks_release_holds_never_run_taps_and_leave_the_group() {
        a.press("ctrl", "hold")
        b.press("tap", "tap")
        group.retire()
        assertEquals(listOf("release ctrl"), a.log)
        assertEquals(listOf("cancel tap"), b.log)
        assertTrue(group.members.isEmpty())
    }

    @Test fun layout_and_state_reach_every_deck_and_a_deck_added_later_starts_up_to_date() {
        group.setLayout(layout(10))
        group.applyState(State(listOf(ButtonState(id = "vol", on = true, unavailable = false, level = 70))))
        val late = FakeDeck()
        group.add(late)
        for (deck in listOf(a, b, late)) {
            val button = deck.shown!!.buttons.single()
            assertEquals(70, button.level)
            assertTrue(button.on)
        }
    }

    @Test fun a_layout_reaches_only_the_decks_of_its_root() {
        val office = FakeDeck()
        group.add(office, "office")
        group.setLayout(layout(10))
        assertNull(office.shown)
        group.setLayout(layout(20).copy(pageId = "office", root = "office"))
        assertEquals("home", a.shown!!.pageId)
        assertEquals("office", office.shown!!.pageId)
        // A folder opened on that slide is still for that slide.
        group.setLayout(layout(30).copy(pageId = "sub", root = "office"))
        assertEquals("home", b.shown!!.pageId)
        assertEquals("sub", office.shown!!.pageId)
        // Rebuilt views start from the last layout of their own root.
        group.retire()
        val again = FakeDeck()
        val other = FakeDeck()
        group.add(again, "office")
        group.add(other, "dev")
        assertEquals("sub", again.shown!!.pageId)
        assertNull(other.shown)
    }

    @Test fun state_before_any_layout_is_ignored() {
        group.applyState(State(listOf(ButtonState(id = "vol", on = true, unavailable = false))))
        val late = FakeDeck()
        group.add(late)
        assertNull(a.shown)
        assertNull(late.shown)
    }
}
