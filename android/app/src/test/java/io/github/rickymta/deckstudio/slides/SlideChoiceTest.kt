package io.github.rickymta.deckstudio.slides

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SlideChoiceTest {
    private val real = listOf("details", "deck", "agenda")

    @Test fun firstRealListLeavesThePlaceholderDeck() {
        assertEquals("details", SlideChoice.pick(null, "deck", real, beforeIsPlaceholder = true))
    }

    @Test fun restoredSlideStillWinsOverThePlaceholder() {
        assertEquals("agenda", SlideChoice.pick("agenda", "deck", real, beforeIsPlaceholder = true))
    }

    @Test fun laterChangesKeepTheVisibleSlide() {
        assertEquals("deck", SlideChoice.pick(null, "deck", real, beforeIsPlaceholder = false))
    }

    @Test fun vanishedSlidesFallBackToTheFirst() {
        assertEquals("details", SlideChoice.pick("gone", "gone", real, beforeIsPlaceholder = false))
        assertNull(SlideChoice.pick(null, null, emptyList(), beforeIsPlaceholder = false))
    }

    @Test fun savedRetiredOverviewFallsBackToTheFirstSlide() {
        assertEquals("details", SlideChoice.pick("overview", "overview", real, beforeIsPlaceholder = false))
        assertEquals("details", SlideChoice.pick("overview", "deck", real, beforeIsPlaceholder = true))
    }
}
