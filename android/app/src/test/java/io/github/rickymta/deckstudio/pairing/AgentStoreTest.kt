package io.github.rickymta.deckstudio.pairing

import io.github.rickymta.deckstudio.net.Credentials
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AgentStoreTest {
    private fun agent(id: String = "A", host: String = "1.1.1.1", token: Byte = 9) =
        SavedAgent(id, host, 8787, ByteArray(32) { token }, "PC")

    @Test fun saveThenLoad() {
        val s = MemoryAgentStore()
        assertNull(s.load())
        s.save(agent())
        assertEquals(agent(), s.load())
    }

    @Test fun saveReplacesPreviousAgent() {
        val s = MemoryAgentStore()
        s.save(agent("A"))
        s.save(agent("B", token = 3))
        assertEquals("B", s.load()!!.agentId)
        assertArrayEquals(ByteArray(32) { 3 }, s.load()!!.token)
    }

    @Test fun updateAddressKeepsToken() {
        val s = MemoryAgentStore()
        s.save(agent())
        s.updateAddress("2.2.2.2", 9000)
        val l = s.load()!!
        assertEquals("2.2.2.2", l.host)
        assertEquals(9000, l.port)
        assertArrayEquals(ByteArray(32) { 9 }, l.token)
        assertEquals("A", l.agentId)
        assertEquals("PC", l.agentName)
    }

    @Test fun updateAddressWithoutAgentIsNoop() {
        val s = MemoryAgentStore()
        s.updateAddress("2.2.2.2", 9000)
        assertNull(s.load())
    }

    @Test fun clearRemoves() {
        val s = MemoryAgentStore()
        s.save(agent())
        s.clear()
        assertNull(s.load())
    }

    @Test fun toStringHidesToken() {
        assertFalse(agent().toString().contains("9, 9"))
        assertTrue(agent().toString().contains("redacted"))
    }

    // ---- AgentSession (agent identity checks) ----
    private val uri = PairingUri("10.0.0.5", 8787, ByteArray(32) { 7 }, "AGENT")

    @Test fun pairedWithMatchingFingerprintSavesAndSwitchesToToken() {
        val store = MemoryAgentStore()
        val s = AgentSession(store, uri)
        assertTrue(s.credentials("Pixel") is Credentials.Pairing)
        assertEquals(AgentSession.PairResult.Saved, s.onPaired("AGENT", ByteArray(32) { 5 }))
        assertEquals("10.0.0.5", store.load()!!.host)
        val c = s.credentials("Pixel") as Credentials.Paired
        assertArrayEquals(ByteArray(32) { 5 }, c.token)
    }

    @Test fun pairedWithWrongFingerprintDoesNotWrite() {
        val store = MemoryAgentStore()
        store.save(agent("OLD"))
        val s = AgentSession(store, uri)
        assertTrue(s.credentials("Pixel") is Credentials.Pairing)
        assertEquals(AgentSession.PairResult.WrongAgent, s.onPaired("OTHER", ByteArray(32)))
        assertEquals("OLD", store.load()!!.agentId)
        assertTrue(s.credentials("Pixel") is Credentials.Paired) // consumed secret never reused
    }

    @Test fun welcomeFromDifferentAgentIsRejected() {
        val store = MemoryAgentStore()
        store.save(agent("A"))
        val s = AgentSession(store, null)
        assertEquals(AgentSession.WelcomeResult.WrongAgent, s.onWelcome("B", "x"))
        assertEquals(AgentSession.WelcomeResult.Ok, s.onWelcome("A", "My PC"))
        assertEquals("My PC", store.load()!!.agentName)
    }

    @Test fun noCredentialsWhenNothingSaved() {
        assertNull(AgentSession(MemoryAgentStore(), null).credentials("x"))
        assertNull(AgentSession(MemoryAgentStore(), null).address())
    }

    @Test fun recreatedAfterSaveUsesPairedToken() {
        val store = MemoryAgentStore()
        val first = AgentSession(store, uri)
        first.credentials("Pixel")
        first.onPaired("AGENT", ByteArray(32) { 5 })
        // Recreated activity: the extra is ignored (null pending) and the store has the token.
        val c = AgentSession(store, null).credentials("Pixel") as Credentials.Paired
        assertArrayEquals(ByteArray(32) { 5 }, c.token)
    }

    @Test fun secretIsHandedOutOnlyOnce() {
        val store = MemoryAgentStore()
        val s = AgentSession(store, uri)
        assertEquals("10.0.0.5", s.address()!!.first)
        assertTrue(s.credentials("Pixel") is Credentials.Pairing)
        // pairingFailed (or any drop) -> no further Pairing credentials, ever
        assertNull(s.credentials("Pixel"))
        store.save(agent("OLD"))
        assertTrue(s.credentials("Pixel") is Credentials.Paired)
    }

    @Test fun pairedIsAcceptedOnlyOncePerAttempt() {
        val store = MemoryAgentStore()
        val s = AgentSession(store, uri)
        assertEquals(AgentSession.PairResult.WrongAgent, s.onPaired("AGENT", ByteArray(32))) // no attempt
        s.credentials("Pixel")
        assertEquals(AgentSession.PairResult.WrongAgent, s.onPaired("OTHER", ByteArray(32)))
        assertEquals(AgentSession.PairResult.WrongAgent, s.onPaired("AGENT", ByteArray(32)))
        assertNull(store.load())
    }

    // ---- discovered address is only a candidate until the agent proves itself ----
    @Test fun candidateIsDialedButNotPersistedUntilWelcome() {
        val store = MemoryAgentStore()
        store.save(agent("A", host = "1.1.1.1"))
        val s = AgentSession(store, null)
        s.offerCandidate("9.9.9.9", 9000)
        assertEquals("9.9.9.9" to 9000, s.address())
        assertEquals("1.1.1.1", store.load()!!.host) // nothing written yet
        assertEquals(AgentSession.WelcomeResult.Ok, s.onWelcome("A", "PC"))
        assertEquals("9.9.9.9", store.load()!!.host)
        assertEquals(9000, store.load()!!.port)
        assertArrayEquals(ByteArray(32) { 9 }, store.load()!!.token)
    }

    @Test fun candidateIsDroppedWhenTheAttemptFailsWithoutWelcome() {
        val store = MemoryAgentStore()
        store.save(agent("A", host = "1.1.1.1"))
        val s = AgentSession(store, null)
        s.offerCandidate("9.9.9.9", 9000)
        assertEquals("9.9.9.9" to 9000, s.address())
        // connection failed / rejected: the next dial falls back to the saved address
        assertEquals("1.1.1.1" to 8787, s.address())
        assertEquals("1.1.1.1", store.load()!!.host)
    }

    @Test fun welcomeFromWrongAgentOnCandidateDoesNotPersistIt() {
        val store = MemoryAgentStore()
        store.save(agent("A", host = "1.1.1.1"))
        val s = AgentSession(store, null)
        s.offerCandidate("9.9.9.9", 9000)
        s.address()
        assertEquals(AgentSession.WelcomeResult.WrongAgent, s.onWelcome("EVIL", "x"))
        assertEquals("1.1.1.1", store.load()!!.host)
    }
}
