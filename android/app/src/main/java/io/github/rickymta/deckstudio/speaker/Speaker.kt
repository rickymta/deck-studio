package io.github.rickymta.deckstudio.speaker

import android.content.Context
import android.content.Intent
import android.os.Build
import android.util.Log
import io.github.rickymta.deckstudio.net.LinkState

/** The speaker as the rest of the app sees it. Main thread only. */
object Speaker {
    var status = SpeakerStatus.OFF
        private set

    private val listeners = ArrayList<(SpeakerStatus) -> Unit>()

    /** Set by the running [SpeakerService]. */
    internal var stopper: (() -> Unit)? = null

    /** Calls [onChange] now and after every change; returns the unsubscribe. */
    fun listen(onChange: (SpeakerStatus) -> Unit): () -> Unit {
        listeners += onChange
        onChange(status)
        return { listeners -= onChange }
    }

    fun toggle(context: Context) {
        if (status.state == LinkState.OFF) start(context) else stop()
    }

    /** Nothing happens if it is on, or if Android (12+) refuses because the app is not on screen. */
    fun start(context: Context) {
        if (status.state != LinkState.OFF) return
        val intent = Intent(context, SpeakerService::class.java)
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        } catch (e: IllegalStateException) {
            Log.w("Speaker", "not allowed to start now", e)
        }
    }

    fun stop() {
        stopper?.invoke()
    }

    internal fun publish(next: SpeakerStatus) {
        if (next == status) return
        status = next
        for (l in listeners.toList()) l(next)
    }
}
