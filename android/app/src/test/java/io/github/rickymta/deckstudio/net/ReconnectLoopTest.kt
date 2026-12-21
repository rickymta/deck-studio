package io.github.rickymta.deckstudio.net

import java.util.Random
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ReconnectLoopTest {
    private class FakeScheduler : Scheduler {
        var delay: Long? = null
        var action: Runnable? = null
        override fun post(delayMs: Long, action: Runnable) { delay = delayMs; this.action = action }
        override fun cancel() { delay = null; action = null }
    }

    private class FakeDiscovery : AgentDiscovery {
        var timeout: Long? = null
        var cb: ((FoundService?) -> Unit)? = null
        override fun find(agentId: String, timeoutMs: Long, callback: (FoundService?) -> Unit) {
            timeout = timeoutMs; cb = callback
        }
        override fun stop() { cb = null; timeout = null }
    }

    private val sched = FakeScheduler()
    private val disc = FakeDiscovery()
    private val policy = ReconnectPolicy(Random(9))
    private var dials = 0
    private var candidate: Pair<String, Int>? = null
    private val loop = ReconnectLoop(
        policy, sched, disc,
        agent = { "abc" to ("10.0.0.2" to 8787) },
        candidate = { h, p -> candidate = h to p },
        dial = { dials++ },
        onWaiting = {},
    )

    private fun failTwice() {
        loop.onClosed(welcomed = false)
        loop.onClosed(welcomed = false)
    }

    @Test
    fun discoveryAttemptWaitsForResultOrTimeoutBeforeDialing() {
        failTwice()
        assertEquals(5000L, disc.timeout)
        assertNull("no reconnect timer while discovering", sched.action)
        assertEquals(0, dials)
        disc.cb!!(null) // 5 s timeout, nothing found
        assertEquals(1, dials)
        assertNull(candidate)
    }

    @Test
    fun foundAtNewAddressOnlyOffersACandidateThenDials() {
        failTwice()
        disc.cb!!(FoundService("10.0.0.9", 9000, mapOf("id" to "abc", "v" to "2")))
        assertEquals("10.0.0.9" to 9000, candidate)
        assertEquals(1, dials)
    }

    @Test
    fun foundAtSameAddressOffersNoCandidate() {
        failTwice()
        disc.cb!!(FoundService("10.0.0.2", 8787, mapOf("id" to "abc", "v" to "2")))
        assertNull(candidate)
        assertEquals(1, dials)
    }

    @Test
    fun dropOfWorkingSessionStartsAtOneSecondWithoutFailure() {
        loop.onClosed(welcomed = true)
        assertEquals(0, policy.failures())
        assertTrue(sched.delay!! in 800L..1200L)
        sched.action!!.run()
        assertEquals(1, dials)
    }

    @Test
    fun cancelStopsTimerAndDiscovery() {
        failTwice()
        loop.cancel()
        assertNull(disc.cb)
        loop.onClosed(welcomed = false)
        loop.cancel()
        assertNull(sched.action)
    }
}
