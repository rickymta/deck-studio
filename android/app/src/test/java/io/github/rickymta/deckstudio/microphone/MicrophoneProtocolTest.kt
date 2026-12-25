package io.github.rickymta.deckstudio.microphone

import kotlinx.serialization.json.Json
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MicrophoneProtocolTest {
    private fun decode(json: String) = MicrophoneProtocol.decode(byteArrayOf(1, 0) + json.toByteArray())

    @Test fun commandsAreRead() {
        assertEquals(MicrophoneCommand.Settings(true), decode("""{"type":"settings","noiseSuppression":true,"new":1}"""))
        assertEquals(MicrophoneCommand.Settings(false), decode("""{"type":"settings","noiseSuppression":false}"""))
        assertEquals(MicrophoneCommand.Stop, decode("""{"type":"stop"}"""))
    }

    @Test fun anythingElseIsIgnored() {
        assertNull(decode("""{"type":"settings"}"""))
        assertNull(decode("""{"type":"settings","noiseSuppression":[]}"""))
        assertNull(decode("""{"type":"keyframe"}"""))
        assertNull(MicrophoneProtocol.decode(byteArrayOf(1, 1, 2)))
    }

    @Test fun formatIsWritten() {
        val m = MicrophoneProtocol.FORMAT
        assertEquals(listOf<Byte>(1, 0), m.take(2))
        assertEquals(
            Json.parseToJsonElement("""{"type":"format","codec":"pcm16","sampleRate":48000,"channels":1,"frameMs":10}"""),
            Json.parseToJsonElement(String(m, 2, m.size - 2)),
        )
        assertEquals(960, MicrophoneProtocol.FRAME_BYTES)
    }

    @Test fun soundIsWritten() = assertArrayEquals(
        byteArrayOf(1, 1, 0, 0, 0, 0, 0, 0, 1, 2, 7, 8),
        MicrophoneProtocol.sound(0x0102, byteArrayOf(7, 8)),
    )
}
