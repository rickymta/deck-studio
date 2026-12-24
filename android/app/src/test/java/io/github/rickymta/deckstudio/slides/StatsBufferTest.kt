package io.github.rickymta.deckstudio.slides

import io.github.rickymta.deckstudio.protocol.StatsPoint
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class StatsBufferTest {
    private fun pt(t: Long, cpu: Double? = 1.0) = StatsPoint(t, cpu, null, null, null, null, null, null)

    /** Everything it holds, oldest first. */
    private fun cpu(b: StatsBuffer) = b.within(Int.MAX_VALUE.toLong()).map { it.cpuLoadPct!! }

    @Test fun capsAtCapacity() {
        val b = StatsBuffer()
        for (i in 0 until 800) b.add(pt(i * 5000L, i.toDouble()))
        assertEquals(720, b.size)
        assertEquals(80.0, cpu(b).first(), 0.0)
        assertEquals(799.0, cpu(b).last(), 0.0)
    }

    @Test fun seedThenAdd() {
        val b = StatsBuffer()
        b.seed((0 until 10).map { pt(it * 5000L, it.toDouble()) })
        b.add(pt(50_000, 10.0))
        assertEquals(11, b.size)
        assertEquals(10.0, cpu(b).last(), 0.0)
        b.seed(listOf(pt(0, 5.0)))
        assertEquals(1, b.size)
    }

    @Test fun seedLargerThanCapacityKeepsNewest() {
        val b = StatsBuffer(10)
        b.seed((0 until 25).map { pt(it * 5000L, it.toDouble()) })
        assertEquals(10, b.size)
        assertEquals(15.0, cpu(b).first(), 0.0)
    }

    @Test fun addSampledKeepsOnePointPerInterval() {
        val b = StatsBuffer()
        var stored = 0
        for (i in 0 until 30) if (b.addSampled(pt(i * 1000L))) stored++
        assertEquals(6, stored) // t = 0, 5, 10, ..., 25 s
        assertFalse(b.addSampled(pt(25_500)))
    }

    @Test fun versionChangesOnlyOnChange() {
        val b = StatsBuffer()
        val v0 = b.version
        b.addSampled(pt(0))
        val v1 = b.version
        b.addSampled(pt(1000)) // dropped
        assertEquals(v1, b.version)
        assertTrue(v1 != v0)
    }

    @Test fun clearEmptiesAndBumpsVersion() {
        val b = StatsBuffer()
        b.add(pt(0))
        val v = b.version
        b.clear()
        assertEquals(0, b.size)
        assertTrue(b.version > v)
    }

    @Test fun withinGoesByTimeFromTheNewestPoint() {
        val b = StatsBuffer()
        assertTrue(b.within(60_000).isEmpty())
        for (t in listOf(0L, 40_000L, 94_000L, 100_000L)) b.add(pt(t))
        assertEquals(listOf(40_000L, 94_000L, 100_000L), b.within(60_000).map { it.t })
        assertEquals(4, b.within(3_600_000).size)
    }
}
