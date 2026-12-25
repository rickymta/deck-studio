package io.github.rickymta.deckstudio.webcam

import android.Manifest
import android.app.Activity
import android.app.NotificationManager
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.widget.Toast
import io.github.rickymta.deckstudio.net.LinkControl
import io.github.rickymta.deckstudio.net.LinkState

/** The phone as the computer's webcam. */
object Webcam : LinkControl<WebcamStatus>(WebcamStatus.OFF, WebcamService::class.java) {
    const val PERMISSION_REQUEST = 8

    /** Set by the running [WebcamService]. */
    internal var flipper: (() -> Unit)? = null
    internal var hider: (() -> Unit)? = null

    /** Turns the camera on, after asking for the permission if needed. [activity] must be on screen. */
    fun request(activity: Activity) {
        val allowed = mayUseCamera(activity)
        if (allowed) start(activity)
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return
        val missing = ArrayList<String>()
        if (!allowed) missing += Manifest.permission.CAMERA
        // The notification says that the camera is on while another app is in front.
        if (Build.VERSION.SDK_INT >= 33 && !granted(activity, Manifest.permission.POST_NOTIFICATIONS)) {
            missing += Manifest.permission.POST_NOTIFICATIONS
        }
        if (missing.isNotEmpty()) activity.requestPermissions(missing.toTypedArray(), PERMISSION_REQUEST)
    }

    /** The answer to [request], from the activity's onRequestPermissionsResult. */
    fun onPermissions(activity: Activity, permissions: Array<out String>, results: IntArray) {
        val i = permissions.indexOf(Manifest.permission.CAMERA)
        if (i < 0) return
        if (results[i] == PackageManager.PERMISSION_GRANTED) {
            start(activity)
        } else {
            Toast.makeText(activity, "Allow the camera for DeckStudio in Android's settings", Toast.LENGTH_LONG).show()
        }
    }

    private fun start(context: Context) {
        if (status.state == LinkState.OFF || status.state == LinkState.RECONNECTING) startService(context)
    }

    /** Front instead of back and the other way round. */
    fun flip() {
        flipper?.invoke()
    }

    /** The app left the screen: without a notification nothing would tell that the camera is on. */
    fun onHidden(context: Context) {
        if (!notificationShows(context)) hider?.invoke()
    }

    fun mayUseCamera(context: Context): Boolean = granted(context, Manifest.permission.CAMERA)

    private fun granted(context: Context, permission: String) = Build.VERSION.SDK_INT < Build.VERSION_CODES.M ||
        context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    private fun notificationShows(context: Context): Boolean {
        val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N && !nm.areNotificationsEnabled()) return false
        return Build.VERSION.SDK_INT < Build.VERSION_CODES.O ||
            nm.getNotificationChannel(WebcamService.CHANNEL)?.importance != NotificationManager.IMPORTANCE_NONE
    }
}
