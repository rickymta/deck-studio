package io.github.rickymta.deckstudio.alerts

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Build
import io.github.rickymta.deckstudio.ConnectActivity
import io.github.rickymta.deckstudio.R

/** Posts reminder and battery notifications with plain framework APIs (no AndroidX). */
object Notifier {
    const val CHANNEL_REMINDERS = "reminders"
    const val CHANNEL_BATTERY = "battery"
    private const val BATTERY_ID = 2001

    fun ensureChannels(c: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val nm = c.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        nm.createNotificationChannel(
            NotificationChannel(CHANNEL_REMINDERS, "Reminders", NotificationManager.IMPORTANCE_DEFAULT),
        )
        nm.createNotificationChannel(
            NotificationChannel(CHANNEL_BATTERY, "Battery", NotificationManager.IMPORTANCE_HIGH),
        )
    }

    fun reminder(c: Context, f: Firing) = post(c, CHANNEL_REMINDERS, f.todoId.hashCode(), f.title, f.body)

    fun battery(c: Context, title: String, body: String) = post(c, CHANNEL_BATTERY, BATTERY_ID, title, body)

    private fun post(c: Context, channel: String, id: Int, title: String, body: String) {
        val nm = c.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N && !nm.areNotificationsEnabled()) return
        ensureChannels(c)
        val open = Intent(c, ConnectActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or
            (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0)
        val tap = PendingIntent.getActivity(c, id, open, flags)
        val b = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(c, channel)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(c).setPriority(
                if (channel == CHANNEL_BATTERY) Notification.PRIORITY_HIGH else Notification.PRIORITY_DEFAULT,
            )
        }
        val n = b.setSmallIcon(R.drawable.ic_stat_deck)
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(Notification.BigTextStyle().bigText(body))
            .setContentIntent(tap)
            .setAutoCancel(true)
            .setOnlyAlertOnce(true)
            .build()
        try {
            nm.notify(id, n)
        } catch (_: SecurityException) {
            // Permission revoked between the check and the call: stay silent.
        }
    }
}
