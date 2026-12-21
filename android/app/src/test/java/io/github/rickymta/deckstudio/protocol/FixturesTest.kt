package io.github.rickymta.deckstudio.protocol

import java.io.File
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

class FixturesTest {
    @Test fun everyFixtureRoundTrips() {
        val dir = File(javaClass.classLoader!!.getResource("client.hello.json")!!.toURI()).parentFile!!
        val files = dir.listFiles { f -> f.name.endsWith(".json") }!!.sortedBy { it.name }
        assertTrue("crypto.vectors.json" in files.map { it.name })
        assertEquals(13, files.size)
        for (f in files) {
            if (f.name == "crypto.vectors.json") continue // not a message; see SessionCryptoTest
            val text = f.readText()
            val original = Json.parseToJsonElement(text)
            val again = when {
                f.name.startsWith("client.") -> Json.parseToJsonElement(Protocol.encode(Protocol.decodeClient(text)))
                f.name.startsWith("server.") -> Json.parseToJsonElement(Protocol.encodeServer(Protocol.decodeServer(text)!!))
                else -> fail("${f.name}: must start with client. or server.")
            }
            assertEquals(f.name, original, again)
        }
    }

    @Test fun unknownServerTypeDecodesToNull() {
        assertNull(Protocol.decodeServer("""{"type":"future","x":1}"""))
        assertNull(Protocol.decodeServer("not json"))
    }
}
