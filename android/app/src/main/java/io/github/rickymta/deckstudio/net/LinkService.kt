package io.github.rickymta.deckstudio.net

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.net.wifi.WifiManager
import android.os.Build
import android.os.PowerManager
import io.github.rickymta.deckstudio.ConnectActivity
import io.github.rickymta.deckstudio.R

/**
 * What the foreground services around a [SideLink] share: the notification with its Stop button,
 * and keeping processor and Wi-Fi awake while they run.
 */
abstract class LinkService(
    private val name: String,
    private val title: String,
    private val notificationId: Int,
    /** `ServiceInfo.FOREGROUND_SERVICE_TYPE_…`, as in the manifest. */
    private val type: Int,
) : Service() {
    private lateinit var wakeLock: PowerManager.WakeLock
    private lateinit var wifiLock: WifiManager.WifiLock
    protected var lastStartId = 0

    @Suppress("DEPRECATION") // WIFI_MODE_FULL_HIGH_PERF: its successor only works with the screen on
    override fun onCreate() {
        super.onCreate()
        wakeLock = (getSystemService(Context.POWER_SERVICE) as PowerManager)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "deckstudio:$name")
            .apply { setReferenceCounted(false) }
        wifiLock = (applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager)
            .createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "deckstudio:$name")
            .apply { setReferenceCounted(false) }
    }

    @SuppressLint("WakelockTimeout") // held exactly while it runs; LinkLogic gives up by itself
    protected fun stayAwake() {
        wakeLock.acquire()
        wifiLock.acquire()
    }

    protected fun letSleep() {
        if (wakeLock.isHeld) wakeLock.release()
        if (wifiLock.isHeld) wifiLock.release()
    }

    /** Off: leaves the foreground. A start that is already on its way keeps the service alive. */
    protected fun leave() {
        letSleep()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            stopForeground(STOP_FOREGROUND_REMOVE)
        } else {
            @Suppress("DEPRECATION")
            stopForeground(true)
        }
        stopSelf(lastStartId)
    }

    protected fun showForeground(text: String) {
        val n = notification(text)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(notificationId, n, type)
        } else {
            startForeground(notificationId, n)
        }
    }

    private fun notification(text: String): Notification {
        val immutable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or immutable
        val open = Intent(this, ConnectActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        val stop = Intent(this, javaClass).setAction(ACTION_STOP)
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            (getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).createNotificationChannel(
                NotificationChannel(name, name.replaceFirstChar(Char::uppercase), NotificationManager.IMPORTANCE_LOW),
            )
            Notification.Builder(this, name)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this).setPriority(Notification.PRIORITY_LOW)
        }
        @Suppress("DEPRECATION") // Action.Builder with an Icon needs API 23
        return builder
            .setSmallIcon(R.drawable.ic_stat_deck)
            .setContentTitle(title)
            .setContentText(text)
            .setContentIntent(PendingIntent.getActivity(this, notificationId, open, flags))
            .setOngoing(true)
            .setShowWhen(false)
            .addAction(
                Notification.Action.Builder(
                    R.drawable.ic_stat_deck, "Stop", PendingIntent.getService(this, notificationId, stop, flags),
                ).build(),
            )
            .build()
    }

    protected companion object {
        const val ACTION_STOP = "io.github.rickymta.deckstudio.STOP"
    }
}
