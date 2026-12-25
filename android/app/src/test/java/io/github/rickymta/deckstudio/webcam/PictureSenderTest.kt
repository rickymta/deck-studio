package io.github.rickymta.deckstudio.webcam

import java.nio.ByteBuffer
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PictureSenderTest {
    private var now = 0L
    private var pts = 0L
    private var asks = 0

    /** Everything taken, and how many messages of the tail have not gone out. */
    private val taken = ArrayList<ByteArray>()
    private var stuck = 0

    private val sender = PictureSender(
        clock = { now },
        queued = { taken.takeLast(stuck).sumOf { it.size.toLong() } },
        send = { taken.add(it) },
        askKeyFrame = { asks++ },
    ).also { it.config = CONFIG }

    /** One picture, 40 ms after the last; true when it went to the computer. */
    private fun picture(key: Boolean = false, unit: ByteArray = if (key) KEY else DELTA): Boolean {
        now += 40
        pts += 40_000
        val before = taken.size
        sender.picture(ByteBuffer.wrap(unit), key, pts)
        return taken.size > before
    }

    private fun payload(m: ByteArray) = m.copyOfRange(11, m.size)

    @Test fun nothingBeforeTheFirstKeyFrame() {
        assertFalse(picture())
        assertTrue(picture(key = true))
        assertTrue(picture())
    }

    @Test fun everyKeyFrameStartsWithSpsAndPps() {
        picture(key = true)
        picture()
        picture(key = true, unit = CONFIG + KEY) // some encoders do it themselves
        assertArrayEquals(CONFIG + KEY, payload(taken[0]))
        assertArrayEquals(DELTA, payload(taken[1]))
        assertArrayEquals(CONFIG + KEY, payload(taken[2]))
    }

    @Test fun theFormatGoesInFrontOfTheFirstPictureItIsAbout() {
        val upright = PictureFormat(1280, 720, 30, 0, Facing.BACK)
        sender.format = upright
        picture() // dropped: no key frame yet
        assertEquals(0, taken.size)
        picture(key = true)
        picture()
        assertEquals(3, taken.size)
        assertArrayEquals(WebcamProtocol.format(upright), taken[0])
        sender.format = upright.copy(rotation = 90)
        picture()
        assertArrayEquals(WebcamProtocol.format(upright.copy(rotation = 90)), taken[3])
        assertEquals(5, taken.size)
    }

    @Test fun aSlowNetworkDropsUpToTheNextKeyFrame() {
        picture(key = true)
        var sent = 0
        while (stuck < 100) { // nothing goes out any more
            if (!picture()) break
            stuck++
            sent++
        }
        assertEquals(13, sent) // 12 more within 500 ms of the first
        assertFalse(picture(key = true)) // also a key frame would only wait
        assertEquals(0, asks)

        stuck = 0 // the network is back
        assertFalse(picture())
        assertFalse(picture())
        assertEquals(1, asks)
        assertTrue(picture(key = true))
        assertTrue(picture())
    }

    @Test fun aShortHiccupDropsNothing() {
        picture(key = true)
        repeat(100) {
            stuck = it % 10
            assertTrue(picture())
        }
    }

    @Test fun aKeyFrameIsAskedForInTime() {
        picture(key = true)
        repeat(42) { picture() }
        assertEquals(0, asks)
        repeat(5) { picture() }
        assertEquals(1, asks)
        picture(key = true)
        repeat(42) { picture() }
        assertEquals(1, asks)
    }

    @Test fun anotherEncoderStartsWithItsOwnKeyFrame() {
        picture(key = true)
        sender.restart()
        sender.config = byteArrayOf(0, 0, 1, 7, 42)
        assertFalse(picture())
        assertTrue(picture(key = true))
        assertArrayEquals(byteArrayOf(0, 0, 1, 7, 42) + KEY, payload(taken.last()))
    }

    @Test fun aPictureTheComputerWouldRefuseIsDropped() {
        assertFalse(picture(key = true, unit = KEY + ByteArray(PictureSender.MAX_MESSAGE)))
        assertFalse(picture())
        assertTrue(picture(key = true))
    }

    @Test fun findsAnSpsInFrontOfThePicture() {
        fun has(vararg b: Byte) = PictureSender.hasSps(ByteBuffer.wrap(b))
        assertTrue(has(0, 0, 0, 1, 0x67, 1))
        assertTrue(has(0, 0, 1, 9, 16, 0, 0, 1, 0x67, 1))
        assertFalse(has(0, 0, 0, 1, 0x65, 0, 0, 1, 0x67))
        assertFalse(has(0, 0, 1))
        assertFalse(has())
    }

    private companion object {
        val CONFIG = byteArrayOf(0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2)
        val KEY = byteArrayOf(0, 0, 0, 1, 0x65, 3, 4)
        val DELTA = byteArrayOf(0, 0, 0, 1, 0x41, 5)
    }
}
