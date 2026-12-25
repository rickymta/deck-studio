package io.github.rickymta.deckstudio.net

import android.content.Context
import android.content.Intent
import android.os.Build
import android.util.Log

/** A [LinkService] as the rest of the app sees it: its status, and how to turn it on and off. Main thread only. */
abstract class LinkControl<S>(off: S, private val service: Class<out LinkService>) {
    var status: S = off
        private set

    private val listeners = ArrayList<(S) -> Unit>()

    /** Set by the running service. */
    internal var stopper: (() -> Unit)? = null

    /** Calls [onChange] now and after every change; returns the unsubscribe. */
    fun listen(onChange: (S) -> Unit): () -> Unit {
        listeners += onChange
        onChange(status)
        return { listeners -= onChange }
    }

    fun stop() {
        stopper?.invoke()
    }

    /** Nothing happens if Android (12+) refuses because the app is not on screen. */
    protected fun startService(context: Context) {
        val intent = Intent(context, service)
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        } catch (e: IllegalStateException) {
            Log.w("LinkControl", "not allowed to start now", e)
        }
    }

    internal fun publish(next: S) {
        if (next == status) return
        status = next
        for (l in listeners.toList()) l(next)
    }
}
