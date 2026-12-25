package io.github.rickymta.deckstudio.alerts

import android.Manifest
import android.app.Activity
import android.app.AlarmManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import io.github.rickymta.deckstudio.protocol.Alerts
import io.github.rickymta.deckstudio.protocol.Todo
import java.util.Calendar

/** Glue between [ReminderStore], the pure [AlertRules], notifications and the single alarm. */
object Reminders {
    const val PERMISSION_REQUEST = 7
    private const val ALARM_CODE = 1

    /** Fires what is due now, then schedules one alarm at the next point (or cancels it). */
    @Synchronized
    fun run(context: Context) {
        val c = context.applicationContext
        val store = ReminderStore.of(c)
        val todos = store.todos()
        val alerts = store.alerts()
        val fired = store.fired()
        val now = nowMinute()

        val firings = AlertRules.dueFirings(todos, alerts, fired, now)
        val newFired = AlertRules.pruneFired(fired + firings.flatMap { it.mark }, todos, alerts, now)
        // Persist before notifying: a process death in between must not repeat the notification.
        if (newFired != fired) store.saveFired(newFired)
        for (f in firings) Notifier.reminder(c, f)

        schedule(c, AlertRules.nextPoint(todos, alerts, newFired, now))
    }

    fun onAgenda(context: Context, agentId: String, todos: List<Todo>) {
        ReminderStore.of(context).saveAgenda(agentId, todos)
        run(context)
    }

    fun onAlerts(context: Context, agentId: String, a: Alerts) {
        ReminderStore.of(context).saveAlerts(agentId, a)
        run(context)
    }

    /** Local optimistic tick: a done to-do stops reminding before the agent echoes. */
    fun onTodoTick(context: Context, id: String, done: Boolean) {
        val store = ReminderStore.of(context)
        val agent = store.agentId() ?: return
        store.saveAgenda(agent, store.todos().map { if (it.id == id) it.copy(done = done) else it })
        run(context)
    }

    /** Forget everything and cancel the alarm (the saved pairing was cleared). */
    @Synchronized
    fun forget(context: Context) {
        ReminderStore.of(context).wipe()
        schedule(context.applicationContext, null)
    }

    /** Asks for POST_NOTIFICATIONS (API 33+) once, when any switch of [a] is on. */
    fun maybeRequestPermission(activity: Activity, a: Alerts) {
        if (Build.VERSION.SDK_INT < 33) return
        val store = ReminderStore.of(activity)
        if (store.notifAsked() || !(a.todoReminders || a.batteryAlerts)) return
        if (requestPermission(activity)) store.markNotifAsked()
    }

    /** False when notifications are allowed already. */
    fun requestPermission(activity: Activity): Boolean {
        if (Build.VERSION.SDK_INT < 33) return false
        if (activity.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) ==
            PackageManager.PERMISSION_GRANTED
        ) {
            return false
        }
        activity.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), PERMISSION_REQUEST)
        return true
    }

    private fun nowMinute(): Long {
        val cal = Calendar.getInstance()
        return AlertRules.localMinute(
            cal.get(Calendar.YEAR),
            cal.get(Calendar.MONTH) + 1,
            cal.get(Calendar.DAY_OF_MONTH),
            cal.get(Calendar.HOUR_OF_DAY),
            cal.get(Calendar.MINUTE),
        )
    }

    private fun toMillis(point: Long): Long {
        val (y, m, d) = AlertRules.civilFromMinute(point).let { Triple(it[0], it[1], it[2]) }
        val minuteOfDay = Math.floorMod(point, 1440L).toInt()
        return Calendar.getInstance().apply {
            clear()
            set(y, m - 1, d, minuteOfDay / 60, minuteOfDay % 60, 0)
            set(Calendar.MILLISECOND, 0)
        }.timeInMillis
    }

    private fun schedule(c: Context, point: Long?) {
        val am = c.getSystemService(Context.ALARM_SERVICE) as? AlarmManager ?: return
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or
            (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0)
        val pi = PendingIntent.getBroadcast(c, ALARM_CODE, Intent(c, ReminderReceiver::class.java), flags)
        if (point == null) {
            am.cancel(pi)
            return
        }
        val at = toMillis(point)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, pi)
        } else {
            am.set(AlarmManager.RTC_WAKEUP, at, pi)
        }
    }
}
