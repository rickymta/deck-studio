package io.github.rickymta.deckstudio.pairing

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class PairingUriTest {
    private val secret = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc"

    @Test fun parsesValidUri() {
        val u = PairingUri.parse("deckstudio://pair?host=10.0.2.2&port=8787&secret=$secret&fp=ABC")!!
        assertEquals("10.0.2.2", u.host)
        assertEquals(8787, u.port)
        assertEquals("ABC", u.agentId)
        assertArrayEquals(ByteArray(32) { 7 }, u.secret)
    }

    @Test fun parsesIpv6Host() {
        val u = PairingUri.parse("deckstudio://pair?host=%5Bfd00%3A%3A1%5D&port=1&secret=$secret&fp=A")!!
        assertEquals("fd00::1", u.host)
        val raw = PairingUri.parse("deckstudio://pair?host=[fd00::1]&port=1&secret=$secret&fp=A")!!
        assertEquals("fd00::1", raw.host)
    }

    @Test fun rejectsWrongScheme() {
        assertNull(PairingUri.parse("http://pair?host=1.2.3.4&port=8787&secret=$secret&fp=A"))
        assertNull(PairingUri.parse("deckstudio://other?host=1.2.3.4&port=8787&secret=$secret&fp=A"))
        assertNull(PairingUri.parse("garbage"))
    }

    @Test fun rejectsMissingParam() {
        assertNull(PairingUri.parse("deckstudio://pair?port=8787&secret=$secret&fp=A"))
        assertNull(PairingUri.parse("deckstudio://pair?host=1.2.3.4&secret=$secret&fp=A"))
        assertNull(PairingUri.parse("deckstudio://pair?host=1.2.3.4&port=8787&fp=A"))
        assertNull(PairingUri.parse("deckstudio://pair?host=1.2.3.4&port=8787&secret=$secret"))
    }

    @Test fun rejectsShortSecret() {
        assertNull(PairingUri.parse("deckstudio://pair?host=1.2.3.4&port=8787&secret=BwcH&fp=A"))
        assertNull(PairingUri.parse("deckstudio://pair?host=1.2.3.4&port=8787&secret=!!!&fp=A"))
    }

    @Test fun rejectsBadPort() {
        for (p in listOf("0", "65536", "-1", "abc", "")) {
            assertNull(p, PairingUri.parse("deckstudio://pair?host=1.2.3.4&port=$p&secret=$secret&fp=A"))
        }
    }

    @Test fun rejectsZoneIdAndDuplicates() {
        assertNull(PairingUri.parse("deckstudio://pair?host=fe80%3A%3A1%25eth0&port=1&secret=$secret&fp=A"))
        assertNull(PairingUri.parse("deckstudio://pair?host=1.2.3.4&host=5.6.7.8&port=1&secret=$secret&fp=A"))
    }

    @Test fun toStringHidesSecret() {
        val u = PairingUri.parse("deckstudio://pair?host=1.2.3.4&port=1&secret=$secret&fp=A")!!
        assertNotNull(u)
        assertEquals(false, u.toString().contains(secret))
    }

    @Test fun roundTripsWithRustFormat() {
        val v4 = PairingUri.parse(
            "deckstudio://pair?host=192.168.1.5&port=8787&secret=BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc&fp=AGENTID",
        )!!
        assertEquals("192.168.1.5", v4.host)
        assertEquals(8787, v4.port)
        assertArrayEquals(ByteArray(32) { 7 }, v4.secret)
        assertEquals("AGENTID", v4.agentId)
        val v6 = PairingUri.parse(
            "deckstudio://pair?host=%5Bfd00%3A%3A1%5D&port=8787&secret=BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc&fp=AGENTID",
        )!!
        assertEquals("fd00::1", v6.host)
        assertEquals(8787, v6.port)
        assertArrayEquals(ByteArray(32) { 7 }, v6.secret)
        assertEquals("AGENTID", v6.agentId)
    }
}
