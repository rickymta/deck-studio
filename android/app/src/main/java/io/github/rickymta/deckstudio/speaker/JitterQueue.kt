package io.github.rickymta.deckstudio.speaker

import java.util.concurrent.TimeUnit
import java.util.concurrent.locks.ReentrantLock
import kotlin.concurrent.withLock

/**
 * Evens out the network between the connection ([offer]) and the player thread ([take]): sound
 * starts once [PREBUFFER_MS] of it is here (or its first frame is that old, so short sounds are
 * heard too), and more than [CAP_MS] means the phone is behind: the oldest is skipped.
 * [graceMs] is how long the player can go on by itself before an empty queue counts as the end.
 */
class JitterQueue(frameMs: Int, private val graceMs: Long, private val clock: () -> Long) {
    private val target = (PREBUFFER_MS / frameMs).toInt().coerceAtLeast(1)
    private val cap = (CAP_MS / frameMs).toInt().coerceAtLeast(target)

    private val lock = ReentrantLock()
    private val arrived = lock.newCondition()
    private val frames = ArrayDeque<ByteArray>()
    private var playing = false
    private var closed = false

    /** When the first waiting frame came, while not playing. */
    private var since = 0L

    /** When the queue ran empty, while playing. */
    private var emptySince = NONE

    fun offer(frame: ByteArray): Unit = lock.withLock {
        if (closed) return
        if (frames.isEmpty() && !playing) since = clock()
        frames.addLast(frame)
        if (frames.size > cap) while (frames.size > target) frames.removeFirst()
        arrived.signal()
    }

    /** The next frame, [DRAINED] once when the sound has ended, null when there is nothing to do yet. */
    fun poll(): ByteArray? = lock.withLock {
        val now = clock()
        if (!playing) {
            if (frames.isEmpty() || (frames.size < target && now - since < PREBUFFER_MS)) return null
            playing = true
            emptySince = NONE
        }
        val next = frames.removeFirstOrNull()
        when {
            next != null -> emptySince = NONE
            emptySince == NONE -> emptySince = now
            now - emptySince >= graceMs -> {
                playing = false
                return DRAINED
            }
        }
        next
    }

    /** Waits for what [poll] returns; null after [close]. */
    fun take(): ByteArray? = lock.withLock {
        while (!closed) {
            poll()?.let { return it }
            if (playing || frames.isNotEmpty()) arrived.await(STEP_MS, TimeUnit.MILLISECONDS) else arrived.await()
        }
        null
    }

    fun close(): Unit = lock.withLock {
        closed = true
        frames.clear()
        arrived.signalAll()
    }

    companion object {
        const val PREBUFFER_MS = 120L
        const val CAP_MS = 300L

        /** Compare by identity. */
        val DRAINED = ByteArray(0)

        private const val STEP_MS = 5L
        private const val NONE = Long.MIN_VALUE
    }
}
