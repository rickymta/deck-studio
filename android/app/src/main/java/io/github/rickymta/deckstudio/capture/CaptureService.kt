package io.github.rickymta.deckstudio.capture

import android.content.Intent
import android.os.HandlerThread
import android.os.IBinder
import android.util.Log
import io.github.rickymta.deckstudio.net.LinkService
import io.github.rickymta.deckstudio.net.LinkState
import io.github.rickymta.deckstudio.net.SideLink

/**
 * Sends the camera or the microphone to the computer, also with another app in front. Runs from
 * [CaptureControl.request] until its [link] to `/plugin/<id>` is off.
 */
abstract class CaptureService(
    name: String,
    title: String,
    notificationId: Int,
    type: Int,
    private val control: CaptureControl<*>,
) : LinkService(name, title, notificationId, type) {
    protected abstract val link: SideLink<*>

    /** What is captured lives on this thread. */
    protected val thread = HandlerThread(name).apply { start() }

    private var stopListening: (() -> Unit)? = null

    /** Off because the permission is missing. */
    protected abstract fun publishRefused()

    /** Off because the app left the screen and may not show a notification. */
    protected abstract fun stopHidden()

    override fun onCreate() {
        super.onCreate()
        control.stopper = { link.stop() }
        control.hider = ::stopHidden
        stopListening = control.listen { if (it.state != LinkState.OFF) showForeground(it.text) }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        lastStartId = startId
        try {
            // Android wants this after every start, also when there is nothing to do.
            showForeground(control.status.text)
        } catch (e: RuntimeException) { // from Android 12 on: not on screen, or no permission
            Log.w("CaptureService", "not allowed to run", e)
            link.stop()
            stopSelf(startId)
            return START_NOT_STICKY
        }
        when {
            intent?.action == ACTION_STOP -> link.stop()
            !control.allowed(this) -> publishRefused()
            else -> begin()
        }
        if (link.state == LinkState.OFF) finish()
        return START_NOT_STICKY
    }

    protected open fun begin() {
        stayAwake()
        link.start()
    }

    /** The link is off. */
    protected open fun finish() = leave()

    /** Swiped away: nobody expects it to stay on after that. */
    override fun onTaskRemoved(rootIntent: Intent?) = link.stop()

    override fun onDestroy() {
        link.stop()
        letSleep()
        stopListening?.invoke()
        control.stopper = null
        control.hider = null
        thread.quitSafely() // after the end that link.stop() has posted
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    protected companion object {
        /** Short: something that turns itself on again much later is a nasty surprise. */
        const val GIVE_UP_MS = 60_000L
    }
}
