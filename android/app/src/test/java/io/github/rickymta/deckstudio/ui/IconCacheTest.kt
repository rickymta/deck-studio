package io.github.rickymta.deckstudio.ui

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class IconCacheTest {
    @get:Rule val tmp = TemporaryFolder()

    private val requested = mutableListOf<String>()
    private val loaded = mutableListOf<String>()
    private var now = 0L

    private fun h(n: Int) = "%016x".format(n)

    /** Fake bitmap: the PNG bytes themselves; size = byte count. */
    private fun cache(
        mem: Int = 1 shl 20,
        diskMax: Long = 1L shl 20,
        inFlight: Int = 4,
        active: Boolean = true,
    ) = IconCache<ByteArray>(
        memBytes = mem,
        diskDir = File(tmp.root, "icons"),
        diskMaxBytes = diskMax,
        maxInFlight = inFlight,
        decode = { if (it.isNotEmpty() && it[0] != 'X'.code.toByte()) it else null },
        sizeOf = { it.size },
        clock = { now },
        request = { requested += it },
    ).also {
        it.onLoaded = { hash -> loaded += hash }
        if (active) it.activate()
    }

    private fun png(n: Int, size: Int = 10) = ByteArray(size) { n.toByte() }

    @Test fun inFlightRequestsAreCapped() {
        val c = cache()
        for (i in 1..6) assertNull(c.get(h(i)))
        assertEquals((1..4).map(::h), requested)
        c.put(h(1), png(1))
        assertEquals((1..5).map(::h), requested) // queued miss is requested as a slot frees
        c.put(h(2), png(2))
        assertEquals((1..6).map(::h), requested)
    }

    @Test fun missingIconIsNotRequestedTwice() {
        val c = cache()
        assertNull(c.get(h(1)))
        assertNull(c.get(h(1)))
        assertNull(c.get(h(1)))
        assertEquals(listOf(h(1)), requested)
        now += IconCache.REQUEST_TIMEOUT_MS + 1
        assertNull(c.get(h(1))) // timed out: given up, not asked again this session
        assertNull(c.get(h(1)))
        assertEquals(listOf(h(1)), requested)
    }

    @Test fun timeoutFreesTheSlotForQueuedMisses() {
        val c = cache(inFlight = 1)
        c.get(h(1)); c.get(h(2))
        assertEquals(listOf(h(1)), requested)
        now += IconCache.REQUEST_TIMEOUT_MS - 1
        c.pump()
        assertEquals(listOf(h(1)), requested)
        now += 2
        c.pump()
        assertEquals(listOf(h(1), h(2)), requested)
    }

    @Test fun putMakesGetHitAndNotifies() {
        val c = cache()
        c.get(h(1))
        c.put(h(1), png(1))
        assertEquals(listOf(h(1)), loaded)
        assertNotNull(c.get(h(1)))
        assertEquals(listOf(h(1)), requested)
    }

    @Test fun diskSurvivesANewInstance() {
        val c = cache()
        c.put(h(7), png(7))
        val c2 = cache()
        assertNotNull(c2.get(h(7)))
        assertTrue(requested.isEmpty())
    }

    @Test fun diskEvictsOldestOverLimit() {
        val c = cache(diskMax = 25)
        c.put(h(1), png(1))
        File(tmp.root, "icons/${h(1)}.png").setLastModified(1_000)
        c.put(h(2), png(2))
        File(tmp.root, "icons/${h(2)}.png").setLastModified(2_000)
        c.put(h(3), png(3)) // 30 bytes > 25: the oldest goes
        val files = File(tmp.root, "icons").list()!!.toSet()
        assertFalse("${h(1)}.png" in files)
        assertTrue("${h(2)}.png" in files)
        assertTrue("${h(3)}.png" in files)
    }

    @Test fun memoryLruBytes() {
        val c = cache(mem = 25)
        c.put(h(1), png(1)); c.put(h(2), png(2))
        // touch 1 so 2 is the least recently used
        assertNotNull(c.get(h(1)))
        c.put(h(3), png(3)) // 30 > 25
        assertTrue(c.inMemory(h(1)))
        assertFalse(c.inMemory(h(2)))
        assertTrue(c.inMemory(h(3)))
        assertTrue(c.memoryBytes() <= 25)
        assertNotNull(c.get(h(2))) // still on disk
    }

    @Test fun badHashNeverTouchesDiskOrNetwork() {
        val c = cache()
        for (bad in listOf("../../etc/passwd", "ABCDEF0123456789", "0123456789abcde", "0123456789abcdef0", "", "0123456789abcdeg")) {
            assertNull(c.get(bad))
            c.put(bad, png(1))
        }
        assertTrue(requested.isEmpty())
        assertTrue(loaded.isEmpty())
        assertFalse(File(tmp.root, "icons").exists() && File(tmp.root, "icons").list()!!.isNotEmpty())
    }

    @Test fun oversizedAndGarbagePayloadsAreRejected() {
        val c = cache()
        c.get(h(1)); c.get(h(2))
        c.put(h(1), ByteArray(IconCache.MAX_PNG_BYTES + 1) { 1 })
        c.put(h(2), byteArrayOf('X'.code.toByte(), 1, 2)) // decoder says no
        assertTrue(loaded.isEmpty())
        assertEquals(0, File(tmp.root, "icons").list()?.size ?: 0)
        assertNull(c.get(h(1)))
        assertEquals(listOf(h(1), h(2)), requested) // failed ones are not re-asked
    }

    @Test fun badBase64PayloadIsRejected() {
        val c = cache()
        c.get(h(1))
        c.putBase64(h(1), "***not base64***")
        assertTrue(loaded.isEmpty())
        c.putBase64(h(1), "AQID") // base64url of 01 02 03
        assertEquals(listOf(h(1)), loaded)
    }

    @Test fun noRequestsUntilActiveAndQueuedMissesGoOutOnActivate() {
        val c = cache(active = false)
        assertNull(c.get(h(1)))
        assertTrue(requested.isEmpty())
        c.activate()
        assertEquals(listOf(h(1)), requested)
    }

    @Test fun deactivateClearsInFlightAndRetriesAfterReconnect() {
        val c = cache()
        c.get(h(1))
        c.deactivate()
        c.activate()
        assertEquals(listOf(h(1), h(1)), requested) // lost request is asked again on the new session
    }

    @Test fun sampleSizeShrinksBigImages() {
        assertEquals(1, IconCache.sampleSize(128, 128, 256))
        assertEquals(1, IconCache.sampleSize(256, 256, 256))
        assertEquals(2, IconCache.sampleSize(512, 512, 256))
        assertEquals(4, IconCache.sampleSize(1100, 600, 256))
        assertEquals(1, IconCache.sampleSize(0, 0, 256))
    }
}
