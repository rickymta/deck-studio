package io.github.rickymta.deckstudio.net

import java.util.Random
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ReconnectPolicyTest {
    private fun within(base: Long, actual: Long) =
        actual in (base * 0.8).toLong()..(base * 1.2).toLong()

    @Test
    fun delaysFollowScheduleWithinJitter() {
        val p = ReconnectPolicy(Random(42))
        listOf(1000L, 2000L, 4000L, 8000L, 15000L).forEachIndexed { i, base ->
            val d = p.nextDelayMs()
            assertTrue("attempt ${i + 1}: $d not within ±20% of $base", within(base, d))
            assertEquals(i + 1, p.failures())
        }
    }

    @Test
    fun jitterActuallyVariesAcrossSeeds() {
        val p = ReconnectPolicy(Random(1))
        val seen = (1..20).map { p.onConnected(); p.nextDelayMs() }.toSet()
        assertTrue(seen.size > 5)
    }

    @Test
    fun capsAt15s() {
        val p = ReconnectPolicy(Random(7))
        repeat(20) {
            val d = p.nextDelayMs()
            assertTrue(d <= 18000L)
        }
        repeat(5) { assertTrue(within(15000L, p.nextDelayMs())) }
    }

    @Test
    fun resetsOnConnected() {
        val p = ReconnectPolicy(Random(3))
        repeat(4) { p.nextDelayMs() }
        p.onConnected()
        assertEquals(0, p.failures())
        assertTrue(within(1000L, p.nextDelayMs()))
        assertFalse(p.shouldDiscover())
    }

    @Test
    fun discoversAtSecondFailureThenEveryFourth() {
        val p = ReconnectPolicy(Random(5))
        val discoverAt = mutableListOf<Int>()
        for (n in 1..15) {
            p.nextDelayMs()
            if (p.shouldDiscover()) discoverAt += n
        }
        assertEquals(listOf(2, 6, 10, 14), discoverAt)
    }

    @Test
    fun shouldDiscoverIsConsumedOncePerQualifyingFailure() {
        val p = ReconnectPolicy(Random(5))
        p.nextDelayMs()
        assertFalse(p.shouldDiscover())
        p.nextDelayMs()
        assertTrue(p.shouldDiscover())
        assertFalse(p.shouldDiscover())
        repeat(3) { p.nextDelayMs(); assertFalse(p.shouldDiscover()) }
        p.nextDelayMs() // failure 6
        assertTrue(p.shouldDiscover())
    }

    @Test
    fun firstDelayDoesNotCountAsFailure() {
        val p = ReconnectPolicy(Random(5))
        assertTrue(within(1000L, p.firstDelayMs()))
        assertEquals(0, p.failures())
    }
}
