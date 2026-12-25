package io.github.rickymta.deckstudio.speaker

import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

class JitterQueueTest {
    private var now = 1000L
    private val q = JitterQueue(frameMs = 10, graceMs = 40) { now }

    private fun offer(range: IntRange) = range.forEach { q.offer(byteArrayOf(it.toByte())) }
    private fun next(): Int? = q.poll()?.let { if (it === JitterQueue.DRAINED) -1 else it[0].toInt() }

    @Test fun startsWith120MsOfSound() {
        offer(1..11)
        assertNull(next())
        offer(12..12)
        assertEquals((1..12).toList(), List(12) { next() })
    }

    @Test fun aShortSoundIsHeardAfter120Ms() {
        offer(1..3)
        now += 119
        assertNull(next())
        now += 1
        assertEquals(listOf(1, 2, 3), List(3) { next() })
    }

    @Test fun moreThan300MsSkipsTo120() {
        offer(1..30)
        assertEquals(1, next())
        offer(31..31) // 30 again
        offer(32..32) // one too many
        assertEquals((21..32).toList(), List(12) { next() })
    }

    @Test fun aShortGapGoesOnWithoutWaiting() {
        offer(1..12)
        repeat(12) { next() }
        assertNull(next())
        now += 39
        assertNull(next())
        offer(13..13)
        assertEquals(13, next())
    }

    @Test fun theEndIsToldOnceAndThenItGathersAgain() {
        offer(1..12)
        repeat(12) { next() }
        assertNull(next())
        now += 40
        assertSame(JitterQueue.DRAINED, q.poll())
        assertNull(next())
        offer(1..11)
        assertNull(next())
        offer(12..12)
        assertEquals(1, next())
    }

    @Test fun takeWaitsForSoundAndEndsOnClose() {
        val real = JitterQueue(10, 40) { System.nanoTime() / 1_000_000 }
        val got = LinkedBlockingQueue<Any>()
        val t = Thread {
            while (true) got.add(real.take() ?: break)
            got.add("closed")
        }
        t.start()
        val frame = byteArrayOf(7)
        real.offer(frame)
        assertSame(frame, got.poll(2, TimeUnit.SECONDS))
        assertSame(JitterQueue.DRAINED, got.poll(2, TimeUnit.SECONDS))
        real.close()
        assertEquals("closed", got.poll(2, TimeUnit.SECONDS))
        real.offer(frame)
        assertNull(real.take())
    }
}
