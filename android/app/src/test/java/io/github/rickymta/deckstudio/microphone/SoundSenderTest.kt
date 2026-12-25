package io.github.rickymta.deckstudio.microphone

import java.nio.ByteBuffer
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SoundSenderTest {
    private var now = 0L
    private var open = true

    /** Taken by the connection, and how much of it the network has not. */
    private val taken = ArrayList<ByteArray>()
    private var queued = 0L
    private var stalled = false

    private val sender = SoundSender(
        clock = { now },
        queued = { queued },
        send = {
            if (open) {
                taken += it
                if (stalled) queued += it.size
            }
            open
        },
    )

    /** Frame [n] is recorded at n * 10 ms. */
    private fun frames(range: IntRange) = range.forEach {
        now = it * 10L
        sender.frame(ByteArray(960), it.toLong())
    }

    private fun sent() = taken.filter { it[1] == 1.toByte() }.map { ByteBuffer.wrap(it).getLong(2).toInt() }

    @Test fun theFormatComesOnceAndFirst() {
        frames(1..3)
        assertArrayEquals(MicrophoneProtocol.FORMAT, taken[0])
        assertEquals(4, taken.size)
        assertEquals(listOf(1, 2, 3), sent())
    }

    @Test fun aShortStallLosesNothing() {
        frames(1..5)
        stalled = true
        frames(6..12)
        stalled = false
        queued = 0
        frames(13..14)
        assertEquals((1..14).toList(), sent())
    }

    @Test fun afterALongStallComesWhatIsNew() {
        frames(1..5)
        stalled = true
        frames(6..400)
        val stuck = sent().size - 5
        assertTrue("$stuck frames cannot be taken back", stuck in 1..2)
        stalled = false
        queued = 0
        frames(401..402)
        val after = sent().drop(5 + stuck)
        assertEquals((after.first()..402).toList(), after)
        assertTrue("${after.first()}", (401 - after.first()) * 10 <= SoundSender.MAX_WAIT_MS)
    }

    @Test fun nothingIsAheadOfTheFormat() {
        open = false
        frames(1..2)
        open = true
        frames(3..3)
        assertArrayEquals(MicrophoneProtocol.FORMAT, taken[0])
        assertEquals(listOf(1, 2, 3), sent())
    }

    @Test fun neverMoreThan200MsWait() {
        val message = MicrophoneProtocol.sound(0, ByteArray(MicrophoneProtocol.FRAME_BYTES)).size
        val connection = (SoundSender.ROOM_BYTES / message + 1) * MicrophoneProtocol.FRAME_MS
        val system = SoundSender.SEND_BUFFER * MicrophoneProtocol.FRAME_MS / message
        assertTrue(SoundSender.MAX_WAIT_MS + connection + system <= 200)
    }
}
