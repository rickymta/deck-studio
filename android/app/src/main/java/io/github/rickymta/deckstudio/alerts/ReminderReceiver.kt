package io.github.rickymta.deckstudio.alerts

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/** The reminder alarm: fire what is due, schedule the next point. The work is tiny. */
class ReminderReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) = Reminders.run(context)
}
