package io.github.rickymta.deckstudio

import io.github.rickymta.deckstudio.AgentAddress.Result
import org.junit.Assert.assertEquals
import org.junit.Test

class AgentAddressTest {
    @Test fun plainHostUsesPortField() {
        assertEquals(Result.Ok("192.168.1.20", 8787), AgentAddress.parse("192.168.1.20", "8787"))
    }

    @Test fun hostPortOverridesPortField() {
        assertEquals(Result.Ok("10.0.2.2", 9000), AgentAddress.parse("10.0.2.2:9000", "8787"))
    }

    @Test fun spacesAreTrimmed() {
        assertEquals(Result.Ok("pc.local", 8787), AgentAddress.parse("  pc.local  ", " 8787 "))
    }

    @Test fun bracketedAndBareIpv6() {
        assertEquals(Result.Ok("fe80::1", 9000), AgentAddress.parse("[fe80::1]:9000", "8787"))
        assertEquals(Result.Ok("fe80::1", 8787), AgentAddress.parse("fe80::1", "8787"))
    }

    @Test fun invalidInputs() {
        assertEquals(Result.BadHost, AgentAddress.parse("", "8787"))
        assertEquals(Result.BadHost, AgentAddress.parse("foo bar", "8787"))
        assertEquals(Result.BadHost, AgentAddress.parse(":8787", "8787"))
        assertEquals(Result.BadHost, AgentAddress.parse("[fe80::1", "8787"))
        assertEquals(Result.BadPort, AgentAddress.parse("host:abc", "8787"))
        assertEquals(Result.BadPort, AgentAddress.parse("host:70000", "8787"))
        assertEquals(Result.BadPort, AgentAddress.parse("host", ""))
    }

    @Test fun wsUrlIsBuiltFromParts() {
        assertEquals("http://10.0.2.2:8787/ws", AgentAddress.wsUrl("10.0.2.2", 8787))
        assertEquals("http://[fe80::1]:8787/ws", AgentAddress.wsUrl("fe80::1", 8787))
        assertEquals("http://10.0.2.2:8787/audio", AgentAddress.wsUrl("10.0.2.2", 8787, "audio"))
        assertEquals("http://10.0.2.2:8787/plugin/webcam", AgentAddress.wsUrl("10.0.2.2", 8787, "plugin/webcam"))
    }
}
