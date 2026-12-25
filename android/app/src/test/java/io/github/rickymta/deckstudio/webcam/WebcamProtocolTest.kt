package io.github.rickymta.deckstudio.webcam

import java.nio.ByteBuffer
import kotlinx.serialization.json.Json
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class WebcamProtocolTest {
    private fun decode(json: String) = WebcamProtocol.decode(byteArrayOf(1, 0) + json.toByteArray())

    @Test fun commandsAreRead() {
        assertEquals(
            WebcamCommand.Settings(CameraSettings(1280, 720, 30, 4_000_000, Facing.FRONT)),
            decode("""{"type":"settings","width":1280,"height":720,"fps":30,"bitrate":4000000,"facing":"front","new":1}"""),
        )
        assertEquals(WebcamCommand.KeyFrame, decode("""{"type":"keyframe"}"""))
        assertEquals(WebcamCommand.Stop, decode("""{"type":"stop"}"""))
    }

    @Test fun absurdSettingsAreCut() {
        assertEquals(
            WebcamCommand.Settings(CameraSettings(3840, 120, 1, 16_000_000, Facing.BACK)),
            decode("""{"type":"settings","width":99999,"height":-1,"fps":0,"bitrate":2000000000,"facing":"back"}"""),
        )
    }

    @Test fun anythingElseIsIgnored() {
        assertNull(decode("""{"type":"zoom"}"""))
        assertNull(decode("""{"type":"settings","width":1280}"""))
        assertNull(decode("""{"type":{}}"""))
        assertNull(decode("[]"))
        assertNull(decode("{"))
        assertNull(WebcamProtocol.decode(byteArrayOf(1)))
        assertNull(WebcamProtocol.decode(byteArrayOf(1, 9, 1)))
    }

    @Test fun startOnTheDeckConnection() {
        assertTrue(WebcamProtocol.isStart(Json.parseToJsonElement("""{"type":"start"}""")))
        assertFalse(WebcamProtocol.isStart(Json.parseToJsonElement("""{"type":"other"}""")))
        assertFalse(WebcamProtocol.isStart(Json.parseToJsonElement("\"start\"")))
    }

    @Test fun formatIsWritten() {
        val m = WebcamProtocol.format(PictureFormat(1280, 720, 30, 90, Facing.BACK))
        assertEquals(listOf<Byte>(1, 0), m.take(2))
        assertEquals(
            Json.parseToJsonElement(
                """{"type":"format","codec":"h264","width":1280,"height":720,"fps":30,"rotation":90,"facing":"back"}""",
            ),
            Json.parseToJsonElement(String(m, 2, m.size - 2)),
        )
    }

    @Test fun picturesAreWritten() {
        val unit = ByteBuffer.wrap(byteArrayOf(9, 5, 6, 9), 1, 2)
        assertArrayEquals(
            byteArrayOf(1, 1, 1, 0, 0, 0, 0, 0, 0, 1, 2, 7, 8, 5, 6),
            WebcamProtocol.picture(true, 0x0102, byteArrayOf(7, 8), unit),
        )
        assertArrayEquals(
            byteArrayOf(1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 3, 5, 6),
            WebcamProtocol.picture(false, 3, ByteArray(0), unit),
        )
    }
}
