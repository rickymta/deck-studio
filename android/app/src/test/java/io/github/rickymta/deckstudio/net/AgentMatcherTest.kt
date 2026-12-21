package io.github.rickymta.deckstudio.net

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AgentMatcherTest {
    private fun svc(host: String, id: String?, v: String? = "2") = FoundService(
        host,
        8787,
        buildMap {
            if (id != null) put("id", id)
            if (v != null) put("v", v)
        },
    )

    @Test
    fun picksMatchingId() {
        val found = listOf(svc("10.0.0.2", "other"), svc("10.0.0.3", "abc"))
        assertEquals("10.0.0.3", AgentMatcher.pick(found, "abc")?.host)
    }

    @Test
    fun ignoresOtherAgents() {
        assertNull(AgentMatcher.pick(listOf(svc("10.0.0.2", "other"), svc("10.0.0.4", null)), "abc"))
    }

    @Test
    fun ignoresWrongVersion() {
        assertNull(AgentMatcher.pick(listOf(svc("10.0.0.2", "abc", "1"), svc("10.0.0.3", "abc", null)), "abc"))
    }

    @Test
    fun nullWhenNone() {
        assertNull(AgentMatcher.pick(emptyList(), "abc"))
    }
}
