package io.github.rickymta.deckstudio.slides

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SlideChoiceTest {
    private val real = listOf("overview", "details", "deck", "agenda")

    @Test fun firstRealListLeavesThePlaceholderDeck() {
        assertEquals("overview", SlideChoice.pick(null, "deck", real, beforeIsPlaceholder = true))
    }

    @Test fun restoredSlideStillWinsOverThePlaceholder() {
        assertEquals("agenda", SlideChoice.pick("agenda", "deck", real, beforeIsPlaceholder = true))
    }

    @Test fun laterChangesKeepTheVisibleSlide() {
        assertEquals("deck", SlideChoice.pick(null, "deck", real, beforeIsPlaceholder = false))
    }

    @Test fun vanishedSlidesFallBackToTheFirst() {
        assertEquals("overview", SlideChoice.pick("gone", "gone", real, beforeIsPlaceholder = false))
        assertNull(SlideChoice.pick(null, null, emptyList(), beforeIsPlaceholder = false))
    }
}
