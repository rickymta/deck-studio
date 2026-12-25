package io.github.rickymta.deckstudio.microphone

import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SoundClockTest {
    private val clock = SoundClock(FRAME)

    @Test fun burstsBecomeEven() {
        // Two frames at once, every 20 ms.
        val pts = (0 until 200).map { clock.next(1_000_000 + it / 2 * 2 * FRAME + FRAME) }
        assertEquals(1_000_000L, pts[0])
        // The second one of each pair is there earlier than the first one told: corrected once.
        assertTrue(pts.zipWithNext { a, b -> b - a }.drop(100).all { it == FRAME })
        assertTrue(pts.zipWithNext().all { (a, b) -> b > a })
    }

    @Test fun aDriftingMicrophoneIsFollowed() {
        // 200 ppm slow, for ten minutes.
        var real = 0.0
        var last = 0L
        repeat(60_000) {
            real += FRAME * 1.0002
            last = clock.next(real.toLong())
        }
        assertTrue("${last - (real - FRAME)}", abs(last - (real - FRAME)) < 1000)
    }

    @Test fun lostSoundIsAGap() {
        var now = 0L
        repeat(100) { now += FRAME; clock.next(now) }
        now += 300_000
        var pts = 0L
        repeat(100) { now += FRAME; pts = clock.next(now) }
        assertEquals(now - FRAME, pts)
    }

    @Test fun soundThatComesLateAfterAllIsNoGapForLong() {
        var now = 0L
        repeat(100) { now += FRAME; clock.next(now) }
        val pts = ArrayList<Long>()
        repeat(60) { now += FRAME; pts += clock.next(now + 300_000) } // looks like a gap
        repeat(200) { now += FRAME; pts += clock.next(now) }
        assertTrue(pts.zipWithNext().all { (a, b) -> b > a })
        assertEquals(now - FRAME, pts.last())
    }

    private companion object {
        const val FRAME = 10_000L
    }
}
