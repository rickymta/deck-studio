package io.github.rickymta.deckstudio.capture

import android.Manifest
import android.app.Activity
import android.app.NotificationManager
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.widget.Toast
import io.github.rickymta.deckstudio.net.LinkControl
import io.github.rickymta.deckstudio.net.LinkState

/** What the camera and the microphone show about themselves. */
interface CaptureStatus {
    val state: LinkState
    val text: String

    /** Why it turned itself off, for the user. */
    val problemText: String?
}

/**
 * The phone's camera or microphone for the computer, as the rest of the app sees it: only on after
 * the user allowed it, and never on without something on screen that says so.
 */
abstract class CaptureControl<S : CaptureStatus>(
    off: S,
    service: Class<out CaptureService>,
    private val permission: String,
    /** Tells the answers to [request] apart in onRequestPermissionsResult. */
    val requestCode: Int,
    /** Of the notification. */
    private val channel: String,
    private val refusedText: String,
) : LinkControl<S>(off, service) {
    /** Set by the running service. */
    internal var hider: (() -> Unit)? = null

    /**
     * Turns it on, after asking for the permission if needed: then this is true, and the answer comes
     * to [activity], which must be on screen.
     */
    fun request(activity: Activity): Boolean {
        val allowed = allowed(activity)
        if (allowed) start(activity)
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return false
        val missing = ArrayList<String>()
        if (!allowed) missing += permission
        // The notification says that it is on while another app is in front.
        if (Build.VERSION.SDK_INT >= 33 && !granted(activity, Manifest.permission.POST_NOTIFICATIONS)) {
            missing += Manifest.permission.POST_NOTIFICATIONS
        }
        if (missing.isNotEmpty()) activity.requestPermissions(missing.toTypedArray(), requestCode)
        return missing.isNotEmpty()
    }

    /** The answer to [request], from the activity's onRequestPermissionsResult. */
    fun onPermissions(activity: Activity, permissions: Array<out String>, results: IntArray) {
        val i = permissions.indexOf(permission)
        if (i < 0) return
        if (results[i] == PackageManager.PERMISSION_GRANTED) {
            start(activity)
        } else {
            Toast.makeText(activity, refusedText, Toast.LENGTH_LONG).show()
        }
    }

    private fun start(context: Context) {
        if (status.state == LinkState.OFF || status.state == LinkState.RECONNECTING) startService(context)
    }

    /** The app left the screen: without a notification nothing would tell that it is on. */
    fun onHidden(context: Context) {
        if (!notificationShows(context)) hider?.invoke()
    }

    fun allowed(context: Context): Boolean = granted(context, permission)

    private fun granted(context: Context, permission: String) = Build.VERSION.SDK_INT < Build.VERSION_CODES.M ||
        context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    private fun notificationShows(context: Context): Boolean {
        val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N && !nm.areNotificationsEnabled()) return false
        return Build.VERSION.SDK_INT < Build.VERSION_CODES.O ||
            nm.getNotificationChannel(channel)?.importance != NotificationManager.IMPORTANCE_NONE
    }
}
