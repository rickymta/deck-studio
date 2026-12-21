package io.github.rickymta.deckstudio.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import io.github.rickymta.deckstudio.crypto.B64
import java.io.File

/**
 * Face icons by hash: memory LRU (by bytes) → disk (`<hash>.png`, oldest-modified evicted) →
 * ask the agent via [request]. At most [maxInFlight] requests are outstanding; further misses
 * queue. A request whose icon never arrives times out after [REQUEST_TIMEOUT_MS] and is not
 * asked again until the next session ([deactivate] → [activate]).
 *
 * Requests only go out while [activate]d (encrypted session established). The cache itself
 * survives reconnects. Thread-safe: `put` runs on the socket thread, `get` on the UI thread.
 * [B] is [Bitmap] in the app; tests use a plain stand-in because android.jar is stubbed in JVM tests.
 */
class IconCache<B : Any>(
    private val memBytes: Int,
    private val diskDir: File,
    private val diskMaxBytes: Long = 20L shl 20,
    private val maxInFlight: Int = 4,
    private val decode: (ByteArray) -> B?,
    private val sizeOf: (B) -> Int,
    private val clock: () -> Long,
    private val request: (String) -> Unit,
    /** Runs disk loads off the UI thread; tests pass a direct or queued one. */
    private val io: (Runnable) -> Unit = defaultIo,
) {
    /** Called (on whichever thread delivered the icon) once an icon became available. */
    @Volatile var onLoaded: ((String) -> Unit)? = null

    // `lock` guards only the in-memory maps and is never held across I/O or decoding.
    private val lock = Any()
    private val mem = LinkedHashMap<String, B>(16, 0.75f, true)
    private var memUsed = 0
    private val inFlight = LinkedHashMap<String, Long>() // hash -> time asked
    private val pending = LinkedHashSet<String>()
    private val failed = HashSet<String>()
    private val diskLoading = HashSet<String>()
    private val diskMissed = HashSet<String>()
    private var active = false

    // `diskLock` serialises file work (background threads only; get() never takes it).
    private val diskLock = Any()
    private var diskTotal = -1L
    @Volatile internal var dirScans = 0

    /** Memory only. A miss starts a background disk load; only a disk miss goes to the network. */
    fun get(hash: String): B? {
        if (!valid(hash)) return null
        var startLoad = false
        val toAsk: List<String>
        synchronized(lock) {
            mem[hash]?.let { return it }
            if (hash in failed || hash in inFlight || hash in diskLoading) return null
            if (hash in diskMissed) {
                pending += hash
            } else {
                diskLoading += hash
                startLoad = true
            }
            toAsk = drain()
        }
        if (startLoad) io(Runnable { loadFromDisk(hash) })
        toAsk.forEach(request)
        return null
    }

    /** Stores a decoded-and-validated PNG; bad or oversized payloads are dropped (hash marked failed). */
    fun put(hash: String, png: ByteArray) {
        if (!valid(hash)) return
        val bmp = if (png.size in 1..MAX_PNG_BYTES) safeDecode(png) else null
        if (bmp != null) writeDisk(hash, png)
        val toAsk: List<String>
        synchronized(lock) {
            inFlight.remove(hash)
            pending.remove(hash)
            diskLoading.remove(hash)
            if (bmp == null) {
                failed += hash
            } else {
                failed.remove(hash)
                diskMissed.remove(hash)
                remember(hash, bmp)
            }
            toAsk = drain()
        }
        toAsk.forEach(request)
        if (bmp != null) onLoaded?.invoke(hash)
    }

    /** [put] for the wire form (base64url, no padding). */
    fun putBase64(hash: String, png: String) {
        if (!valid(hash)) return
        val bytes = if (png.length > MAX_PNG_BYTES / 3 * 4 + 8) null else B64.decode(png)
        put(hash, bytes ?: ByteArray(0))
    }

    /** Encrypted session is up: send everything queued. */
    fun activate() {
        val toAsk: List<String>
        synchronized(lock) {
            active = true
            toAsk = drain()
        }
        toAsk.forEach(request)
    }

    /** Session ended: outstanding requests are lost, so they go back in the queue for the next one. */
    fun deactivate() {
        synchronized(lock) {
            active = false
            val lost = inFlight.keys.toList()
            inFlight.clear()
            failed.clear()
            val rest = pending.toList()
            pending.clear()
            pending.addAll(lost)
            pending.addAll(rest)
        }
    }

    /** Expires stale requests and sends queued ones; call now and then (e.g. with the ping). */
    fun pump() {
        val toAsk = synchronized(lock) { drain() }
        toAsk.forEach(request)
    }

    internal fun inMemory(hash: String) = synchronized(lock) { hash in mem }

    internal fun memoryBytes() = synchronized(lock) { memUsed }

    private fun safeDecode(png: ByteArray): B? =
        try {
            decode(png)
        } catch (_: OutOfMemoryError) {
            null
        } catch (_: Exception) {
            null
        }

    // Under lock. Returns what must be requested; the caller sends it outside the lock.
    private fun drain(): List<String> {
        val now = clock()
        val it = inFlight.entries.iterator()
        while (it.hasNext()) {
            val e = it.next()
            if (now - e.value >= REQUEST_TIMEOUT_MS) {
                failed += e.key
                it.remove()
            }
        }
        if (!active) return emptyList()
        val out = ArrayList<String>()
        val p = pending.iterator()
        while (p.hasNext() && inFlight.size < maxInFlight) {
            val h = p.next()
            p.remove()
            if (h in failed || h in inFlight) continue
            inFlight[h] = now
            out += h
        }
        return out
    }

    private fun remember(hash: String, bmp: B) {
        mem.remove(hash)?.let { memUsed -= sizeOf(it) }
        mem[hash] = bmp
        memUsed += sizeOf(bmp)
        val it = mem.entries.iterator()
        while (memUsed > memBytes && it.hasNext()) {
            val e = it.next()
            if (e.key == hash && mem.size == 1) break // a lone oversized icon stays
            memUsed -= sizeOf(e.value)
            it.remove()
        }
    }

    private fun file(hash: String) = File(diskDir, "$hash.png")

    // Background thread.
    private fun loadFromDisk(hash: String) {
        var bmp: B? = null
        try {
            synchronized(diskLock) {
                val f = file(hash)
                if (f.isFile && f.length() <= MAX_PNG_BYTES) {
                    bmp = safeDecode(f.readBytes())
                    if (bmp == null) f.delete() else f.setLastModified(System.currentTimeMillis())
                }
            }
        } catch (_: Exception) {
            bmp = null
        }
        val loaded = bmp
        val toAsk: List<String>
        synchronized(lock) {
            if (!diskLoading.remove(hash)) return // a put() raced us and already settled this hash
            if (loaded != null) {
                remember(hash, loaded)
            } else {
                diskMissed += hash
                if (hash !in inFlight && hash !in failed) pending += hash
            }
            toAsk = drain()
        }
        toAsk.forEach(request)
        if (loaded != null) onLoaded?.invoke(hash)
    }

    private fun writeDisk(hash: String, png: ByteArray) {
        try {
            synchronized(diskLock) {
                if (!diskDir.isDirectory && !diskDir.mkdirs()) return
                if (diskTotal < 0) {
                    dirScans++
                    diskTotal = diskDir.listFiles { f -> f.isFile }?.sumOf { it.length() } ?: 0L
                }
                val dest = file(hash)
                val old = if (dest.isFile) dest.length() else 0L
                val tmp = File(diskDir, "$hash.tmp")
                tmp.writeBytes(png)
                if (!tmp.renameTo(dest)) {
                    tmp.delete()
                    return
                }
                diskTotal += png.size - old
                if (diskTotal > diskMaxBytes) evictDisk()
            }
        } catch (_: Exception) {
            diskTotal = -1L // unknown now; rescan on the next write
        }
    }

    // Under diskLock; runs only when the running total says we are over the limit.
    private fun evictDisk() {
        dirScans++
        val files = (diskDir.listFiles { f -> f.isFile } ?: return)
            .map { Triple(it, it.lastModified(), it.length()) } // stat each file once
            .sortedBy { it.second }
        var total = files.sumOf { it.third }
        for ((f, _, len) in files) {
            if (total <= diskMaxBytes) break
            if (f.delete()) total -= len
        }
        diskTotal = total
    }

    companion object {
        const val REQUEST_TIMEOUT_MS = 10_000L
        const val MAX_PNG_BYTES = 256 * 1024
        private val HASH = Regex("^[0-9a-f]{16}$")

        private val defaultIo: (Runnable) -> Unit by lazy {
            val ex = java.util.concurrent.Executors.newSingleThreadExecutor { r ->
                Thread(r, "icon-disk").apply { isDaemon = true }
            }
            ({ r: Runnable -> ex.execute(r) })
        }

        const val MAX_DIM = 1024

        fun valid(hash: String) = HASH.matches(hash)

        /** Power-of-two subsampling that keeps the longer side ≥ [cap] (never below 1). */
        fun sampleSize(w: Int, h: Int, cap: Int): Int {
            var s = 1
            val longest = maxOf(w, h)
            while (longest / (s * 2) >= cap) s *= 2
            return s
        }

        fun decodeBitmap(png: ByteArray, cap: Int): Bitmap? {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(png, 0, png.size, bounds)
            if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
            if (bounds.outWidth > MAX_DIM || bounds.outHeight > MAX_DIM) return null
            val opts = BitmapFactory.Options().apply {
                inSampleSize = sampleSize(bounds.outWidth, bounds.outHeight, cap)
            }
            return BitmapFactory.decodeByteArray(png, 0, png.size, opts)
        }

        /** The app's cache: ~1/16 of the heap in memory (≥ 2 MB), 20 MB under `cacheDir/icons`. */
        fun forApp(context: Context, cap: Int, request: (String) -> Unit): IconCache<Bitmap> {
            val heap = Runtime.getRuntime().maxMemory() / 16
            return IconCache(
                memBytes = heap.coerceIn(2L shl 20, 16L shl 20).toInt(),
                diskDir = File(context.cacheDir, "icons"),
                decode = { decodeBitmap(it, cap) },
                sizeOf = { it.byteCount },
                clock = android.os.SystemClock::elapsedRealtime,
                request = request,
            )
        }
    }
}
