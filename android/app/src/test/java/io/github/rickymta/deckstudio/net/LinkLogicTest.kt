package io.github.rickymta.deckstudio.net

import java.util.Random
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class LinkLogicTest {
    private enum class Problem { DISCONNECTED, GAVE_UP }

    private var now = 0L
    private var pending: Runnable? = null
    private var search: ((FoundService?) -> Unit)? = null
    private var candidate: Pair<String, Int>? = null
    private var dials = 0
    private var hangUps = 0
    private val shown = ArrayList<Pair<LinkState, Problem?>>()

    private val logic = LinkLogic(
        ReconnectPolicy(Random(1)),
        object : Scheduler {
            override fun post(delayMs: Long, action: Runnable) { pending = action }
            override fun cancel() { pending = null }
        },
        object : AgentDiscovery {
            override fun find(agentId: String, timeoutMs: Long, callback: (FoundService?) -> Unit) { search = callback }
            override fun stop() { search = null }
        },
        agent = { "abc" to ("10.0.0.2" to 8787) },
        candidate = { h, p -> candidate = h to p },
        clock = { now },
        dial = { dials++ },
        hangUp = { hangUps++ },
        gaveUp = Problem.GAVE_UP,
        giveUpMs = GIVE_UP_MS,
        onStatus = { state, problem -> shown += state to problem },
    )

    private val state get() = logic.state

    @Test fun turnsOnAndOff() {
        logic.start()
        logic.start() // a second tap before anything happened
        assertEquals(1, dials)
        logic.onStreaming()
        logic.stop()
        assertEquals(1, hangUps)
        assertEquals(
            listOf(LinkState.CONNECTING, LinkState.ON, LinkState.OFF),
            shown.map { it.first },
        )
        assertNull(shown.last().second)
    }

    @Test fun aLostConnectionIsDialedAgain() {
        logic.start()
        logic.onStreaming()
        logic.onClosed()
        assertEquals(LinkState.RECONNECTING, state)
        pending!!.run()
        assertEquals(2, dials)
        logic.onStreaming()
        assertEquals(LinkState.ON, state)
    }

    @Test fun aStartWhileWaitingDialsAtOnce() {
        logic.start()
        logic.onClosed()
        logic.start()
        assertNull(pending)
        assertEquals(2, dials)
        assertEquals(LinkState.RECONNECTING, state)
    }

    @Test fun offCancelsAPendingReconnect() {
        logic.start()
        logic.onClosed()
        val late = pending!!
        logic.stop()
        assertNull(pending)
        late.run()
        logic.onClosed()
        logic.onStreaming()
        assertEquals(1, dials)
        assertEquals(LinkState.OFF, state)
    }

    @Test fun aComputerWithANewAddressIsSearched() {
        logic.start()
        logic.onClosed()
        logic.onClosed()
        assertNotNull(search)
        search!!(FoundService("10.0.0.9", 8787, emptyMap()))
        assertEquals("10.0.0.9" to 8787, candidate)
        assertEquals(2, dials)
    }

    @Test fun aProblemStopsForGood() {
        logic.start()
        logic.onStreaming()
        logic.stop(Problem.DISCONNECTED)
        logic.onClosed()
        assertNull(pending)
        assertEquals(LinkState.OFF to Problem.DISCONNECTED, shown.last())
        logic.start() // the next tap forgets it
        assertEquals(LinkState.CONNECTING to null, shown.last())
    }

    @Test fun tenMinutesWithoutTheComputerTurnItOff() {
        logic.start()
        now = GIVE_UP_MS * 3
        logic.onStreaming()
        now += GIVE_UP_MS * 3 // a long session does not count
        logic.onClosed()
        now += GIVE_UP_MS - 1
        logic.onClosed()
        assertEquals(LinkState.RECONNECTING, state)
        now += 1
        logic.onClosed()
        assertEquals(LinkState.OFF to Problem.GAVE_UP, shown.last())
    }

    private companion object {
        const val GIVE_UP_MS = 10 * 60_000L
    }
}
