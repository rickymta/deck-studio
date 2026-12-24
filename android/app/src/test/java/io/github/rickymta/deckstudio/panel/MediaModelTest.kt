package io.github.rickymta.deckstudio.panel

import io.github.rickymta.deckstudio.protocol.Media
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class MediaModelTest {
    private val track = Media(
        app = "Player",
        title = "Song",
        artist = "Artist",
        album = "Album",
        playing = true,
        positionMs = 10_000,
        durationMs = 60_000,
        art = "0123456789abcdef",
    )

    @Test fun media_model_none() {
        for (m in listOf(null, Media(none = true))) {
            val v = MediaModel.view(m, 0, 5_000)
            assertTrue(v.nothing)
            assertEquals("Nothing playing", v.title)
            assertEquals("Now playing", v.label)
            assertEquals("", v.subtitle)
            assertFalse(v.playing)
            assertNull(v.progress)
            assertNull(v.art)
            // Nothing moves, so the clock never causes a redraw.
            assertEquals(v, MediaModel.view(m, 0, 6_000))
        }
    }

    @Test fun a_track_shows_its_texts() {
        val v = MediaModel.view(track, 0, 0)
        assertFalse(v.nothing)
        assertEquals("Player", v.label)
        assertEquals("Song", v.title)
        assertEquals("Artist · Album", v.subtitle)
        assertEquals("0123456789abcdef", v.art)
        assertEquals("Artist", MediaModel.view(track.copy(album = ""), 0, 0).subtitle)
        assertEquals("Album", MediaModel.view(track.copy(artist = ""), 0, 0).subtitle)
        assertEquals("", MediaModel.view(track.copy(artist = "", album = ""), 0, 0).subtitle)
    }

    @Test fun position_moves_on_while_playing() {
        val v = MediaModel.view(track, 1_000, 6_000)
        assertEquals(15_000, v.positionMs)
        assertEquals(0.25f, v.progress!!, 1e-6f)
        assertEquals(10_000, MediaModel.view(track, 6_000, 1_000).positionMs) // never backwards
    }

    @Test fun position_stays_while_paused() {
        val paused = track.copy(playing = false)
        assertEquals(10_000, MediaModel.view(paused, 1_000, 6_000).positionMs)
        assertEquals(MediaModel.view(paused, 1_000, 6_000), MediaModel.view(paused, 1_000, 9_000))
    }

    @Test fun position_is_capped_at_the_duration() {
        val v = MediaModel.view(track, 0, 900_000)
        assertEquals(60_000, v.positionMs)
        assertEquals(1f, v.progress!!, 0f)
    }

    @Test fun an_unknown_duration_has_no_progress_and_no_end() {
        val v = MediaModel.view(track.copy(durationMs = 0), 0, 900_000)
        assertNull(v.progress)
        assertEquals(910_000, v.positionMs)
        assertEquals("—", v.durationText)
        assertEquals("1:00", MediaModel.view(track, 0, 0).durationText)
    }

    @Test fun time() {
        assertEquals("2:51", MediaModel.time(171_000))
        assertEquals("0:00", MediaModel.time(0))
        assertEquals("0:09", MediaModel.time(9_999))
        assertEquals("1:02:03", MediaModel.time(3_723_000))
    }

    private fun hit(x: Float, y: Float, radius: Float = 15f) = MediaModel.hit(x, y, cx = 100f, cy = 50f, gap = 40f, radius = radius)

    @Test fun hit_finds_the_button_under_a_tap() {
        assertEquals("prev", hit(60f, 50f))
        assertEquals("playPause", hit(100f, 50f))
        assertEquals("next", hit(140f, 50f))
        assertEquals("next", hit(150f, 58f))
    }

    @Test fun hit_is_null_between_and_outside_the_buttons() {
        assertNull(hit(80f, 50f))
        assertNull(hit(120f, 50f))
        assertNull(hit(40f, 50f))
        assertNull(hit(100f, 70f))
    }

    @Test fun the_nearest_button_wins_where_two_reach() {
        assertEquals("prev", hit(79f, 50f, radius = 30f))
        assertEquals("playPause", hit(81f, 50f, radius = 30f))
    }

    @Test fun a_tap_counts_when_it_ends_on_the_button_it_started_on() {
        val tap = MediaModel.Tap()
        tap.down("next")
        assertEquals("next", tap.up("next"))
        assertNull(tap.up("next")) // only once
        tap.down("next")
        assertNull(tap.up("playPause"))
        tap.down("next")
        assertNull(tap.up(null))
        tap.down(null)
        assertNull(tap.up("next"))
    }

    @Test fun a_gesture_taken_over_by_a_swipe_or_a_second_finger_is_no_tap() {
        val tap = MediaModel.Tap()
        tap.down("prev")
        tap.abandon()
        assertNull(tap.up("prev"))
    }
}
