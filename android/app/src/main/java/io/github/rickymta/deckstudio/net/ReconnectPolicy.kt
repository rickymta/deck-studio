package io.github.rickymta.deckstudio.net

import java.util.Random

/**
 * Backoff schedule for reconnecting: 1 s, 2 s, 4 s, 8 s, then 15 s, each ×[0.8, 1.2].
 * [onConnected] (call on `welcome`) restarts it. Not thread-safe: use from the main thread.
 */
class ReconnectPolicy(private val random: Random = Random()) {
    private var failures = 0

    /** Delay before the next attempt; counts one more failure. */
    fun nextDelayMs(): Long {
        val base = BASE_MS[minOf(failures, BASE_MS.size - 1)]
        failures++
        val jitter = 1.0 - JITTER + random.nextDouble() * 2 * JITTER
        return (base * jitter).toLong()
    }

    /** Delay after a working session dropped: restarts the schedule at 1 s without counting a failure. */
    fun firstDelayMs(): Long = (BASE_MS[0] * (1.0 - JITTER + random.nextDouble() * 2 * JITTER)).toLong()

    fun failures(): Int = failures

    fun onConnected() {
        failures = 0
        discoverConsumedAt = -1
    }

    private var discoverConsumedAt = -1

    /**
     * True once when failures() reaches 2, then once per 4 further failures (6, 10, …); the
     * answer is consumed on read, so a second call for the same failure returns false.
     */
    fun shouldDiscover(): Boolean {
        val due = failures >= DISCOVER_FIRST && (failures - DISCOVER_FIRST) % DISCOVER_EVERY == 0
        if (!due || discoverConsumedAt == failures) return false
        discoverConsumedAt = failures
        return true
    }

    private companion object {
        val BASE_MS = longArrayOf(1000, 2000, 4000, 8000, 15000)
        const val JITTER = 0.2
        const val DISCOVER_FIRST = 2
        const val DISCOVER_EVERY = 4
    }
}
