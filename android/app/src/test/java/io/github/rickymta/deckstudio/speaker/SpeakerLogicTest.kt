package io.github.rickymta.deckstudio.speaker

import io.github.rickymta.deckstudio.net.AgentDiscovery
import io.github.rickymta.deckstudio.net.FoundService
import io.github.rickymta.deckstudio.net.ReconnectPolicy
import io.github.rickymta.deckstudio.net.Scheduler
import java.util.Random
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class SpeakerLogicTest {
    private var now = 0L
    private var pending: Runnable? = null
    private var search: ((FoundService?) -> Unit)? = null
    private var candidate: Pair<String, Int>? = null
    private var dials = 0
    private var hangUps = 0
    private val shown = ArrayList<SpeakerStatus>()

    private val logic = SpeakerLogic(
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
        onStatus = { shown += it },
    )

    private val state get() = logic.status.state

    @Test fun turnsOnAndOff() {
        logic.start()
        logic.start() // a second tap before anything happened
        assertEquals(1, dials)
        logic.onStreaming()
        logic.stop()
        assertEquals(1, hangUps)
        assertEquals(
            listOf(SpeakerState.CONNECTING, SpeakerState.ON, SpeakerState.OFF),
            shown.map { it.state },
        )
        assertNull(logic.status.problem)
    }

    @Test fun aLostConnectionIsDialedAgain() {
        logic.start()
        logic.onStreaming()
        logic.onClosed()
        assertEquals(SpeakerState.RECONNECTING, state)
        pending!!.run()
        assertEquals(2, dials)
        logic.onStreaming()
        assertEquals(SpeakerState.ON, state)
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
        assertEquals(SpeakerState.OFF, state)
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
        logic.stop(SpeakerProblem.DISCONNECTED)
        logic.onClosed()
        assertNull(pending)
        assertEquals(SpeakerStatus(SpeakerState.OFF, SpeakerProblem.DISCONNECTED), logic.status)
        logic.start() // the next tap forgets it
        assertEquals(SpeakerStatus(SpeakerState.CONNECTING), logic.status)
    }

    @Test fun tenMinutesWithoutTheComputerTurnItOff() {
        logic.start()
        now = SpeakerLogic.GIVE_UP_MS * 3
        logic.onStreaming()
        now += SpeakerLogic.GIVE_UP_MS * 3 // a long session does not count
        logic.onClosed()
        now += SpeakerLogic.GIVE_UP_MS - 1
        logic.onClosed()
        assertEquals(SpeakerState.RECONNECTING, state)
        now += 1
        logic.onClosed()
        assertEquals(SpeakerStatus(SpeakerState.OFF, SpeakerProblem.GAVE_UP), logic.status)
    }
}
