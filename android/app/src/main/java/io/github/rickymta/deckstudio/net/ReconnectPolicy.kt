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

    fun failures(): Int = failures

    fun onConnected() {
        failures = 0
    }

    /** True after the 2nd consecutive failure, then after every 4th failure beyond that. */
    fun shouldDiscover(): Boolean = failures >= DISCOVER_FIRST && (failures - DISCOVER_FIRST) % DISCOVER_EVERY == 0

    private companion object {
        val BASE_MS = longArrayOf(1000, 2000, 4000, 8000, 15000)
        const val JITTER = 0.2
        const val DISCOVER_FIRST = 2
        const val DISCOVER_EVERY = 4
    }
}
