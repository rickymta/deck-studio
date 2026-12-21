package io.github.rickymta.deckstudio.alerts

import io.github.rickymta.deckstudio.protocol.Alerts
import org.junit.Assert.assertEquals
import org.junit.Test

class BatteryMonitorTest {
    private val sent = mutableListOf<Pair<Int, Boolean>>()
    private val notified = mutableListOf<Pair<String, String>>()
    private var sendOk = true

    private fun monitor() = BatteryMonitor(
        settings = { Alerts() },
        notify = { t, b -> notified += t to b },
        send = { p, c -> sent += p to c; sendOk },
    )

    @Test fun sendsOnlyOnChange() {
        val m = monitor()
        m.onReading(50, false)
        m.onReading(50, false)
        assertEquals(listOf(50 to false), sent)
        m.onReading(49, false)
        m.onReading(49, true)
        assertEquals(listOf(50 to false, 49 to false, 49 to true), sent)
    }

    @Test fun resendsAfterWelcome() {
        val m = monitor()
        m.onReading(50, false)
        m.onWelcomed()
        assertEquals(listOf(50 to false, 50 to false), sent)
    }

    @Test fun welcomeWithoutReadingSendsNothing() {
        monitor().onWelcomed()
        assertEquals(emptyList<Pair<Int, Boolean>>(), sent)
    }

    @Test fun failedSendRetriedOnNextReading() {
        val m = monitor()
        sendOk = false
        m.onReading(50, false)
        m.onReading(50, false)
        assertEquals(2, sent.size)
        sendOk = true
        m.onReading(50, false)
        m.onReading(50, false)
        assertEquals(3, sent.size)
    }

    @Test fun localAlertOncePerThreshold() {
        val m = monitor()
        listOf(25, 20, 19, 18).forEach { m.onReading(it, false) }
        assertEquals(listOf(AlertRules.batteryTextPhone(20)), notified)
    }

    @Test fun restoredWarnedStateDoesNotWarnAgain() {
        val kv = HashMap<String, Pair<Boolean, Boolean>>()
        fun m(initial: Pair<Boolean, Boolean>) = BatteryMonitor(
            settings = { Alerts() },
            notify = { t, b -> notified += t to b },
            send = { p, c -> sent += p to c; sendOk },
            watch = BatteryWatch(initial.first, initial.second) { f, s -> kv["w"] = f to s },
        )
        m(false to false).onReading(18, false)
        assertEquals(1, notified.size)
        // A recreated activity restores the persisted flags and stays quiet at the same level.
        m(kv.getValue("w")).onReading(18, false)
        assertEquals(1, notified.size)
        // Charging resets the persisted state.
        m(kv.getValue("w")).onReading(18, true)
        assertEquals(false to false, kv["w"])
    }
}
