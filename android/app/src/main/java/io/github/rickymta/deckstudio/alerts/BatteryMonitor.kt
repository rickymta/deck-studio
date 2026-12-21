package io.github.rickymta.deckstudio.alerts

import io.github.rickymta.deckstudio.protocol.Alerts

/**
 * Turns battery readings into a local low-battery alert and `battery` reports for the agent.
 * Pure Kotlin so it is JVM-testable; the broadcast receiver lives in DeckActivity.
 */
class BatteryMonitor(
    private val settings: () -> Alerts,
    private val notify: (String, String) -> Unit,
    private val send: (Int, Boolean) -> Boolean,
    private val watch: BatteryWatch = BatteryWatch(),
) {
    private var latest: Pair<Int, Boolean>? = null
    private var lastSent: Pair<Int, Boolean>? = null

    fun onReading(pct: Int, charging: Boolean) {
        val s = settings()
        if (watch.onReading(pct, charging, s) != null && s.batteryAlerts) {
            val (title, body) = AlertRules.batteryTextPhone(pct)
            notify(title, body)
        }
        val reading = pct to charging
        latest = reading
        if (reading != lastSent && send(pct, charging)) lastSent = reading
    }

    /** A new encrypted session is up: the agent knows nothing yet, so report the latest reading again. */
    fun onWelcomed() {
        lastSent = null
        latest?.let { (pct, charging) -> if (send(pct, charging)) lastSent = pct to charging }
    }
}
