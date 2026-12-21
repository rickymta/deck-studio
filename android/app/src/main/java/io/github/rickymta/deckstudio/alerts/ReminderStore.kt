package io.github.rickymta.deckstudio.alerts

import android.content.Context
import android.content.SharedPreferences
import io.github.rickymta.deckstudio.protocol.Alerts
import io.github.rickymta.deckstudio.protocol.Protocol
import io.github.rickymta.deckstudio.protocol.Todo
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer

/** Minimal string key-value seam so [ReminderStore] runs in JVM tests. `null` removes the key. */
interface KeyValue {
    fun getString(k: String): String?
    fun putString(k: String, v: String?)

    /** Writes several keys; [PrefsKeyValue] does it in one commit. */
    fun putAll(values: Map<String, String?>) {
        for ((k, v) in values) putString(k, v)
    }
}

class PrefsKeyValue(private val prefs: SharedPreferences) : KeyValue {
    override fun getString(k: String): String? = prefs.getString(k, null)

    // Synchronous: a fired mark must survive process death right after it is written.
    override fun putString(k: String, v: String?) = putAll(mapOf(k to v))

    override fun putAll(values: Map<String, String?>) {
        val e = prefs.edit()
        for ((k, v) in values) if (v == null) e.remove(k) else e.putString(k, v)
        e.commit()
    }
}

/**
 * The last agenda and alert settings from the agent plus the reminders already fired. Kept across
 * disconnects (offline reminders); everything is dropped when a different agent shows up or on
 * [wipe]. Unreadable JSON reads as empty/default.
 */
class ReminderStore(private val kv: KeyValue) {
    private val todoList = ListSerializer(Todo.serializer())
    private val stringList = ListSerializer(String.serializer())

    fun agentId(): String? = kv.getString(AGENT_ID)

    fun todos(): List<Todo> = decode(TODOS, todoList) ?: emptyList()

    fun alerts(): Alerts = decode(ALERTS, Alerts.serializer()) ?: Alerts()

    fun fired(): Set<String> = decode(FIRED, stringList)?.toSet() ?: emptySet()

    /** True once the agent has sent settings (otherwise [alerts] is just the defaults). */
    fun hasAlerts(): Boolean = kv.getString(ALERTS) != null

    fun saveAgenda(agentId: String, todos: List<Todo>) =
        save(agentId, TODOS, Protocol.json.encodeToString(todoList, todos))

    fun saveAlerts(agentId: String, a: Alerts) =
        save(agentId, ALERTS, Protocol.json.encodeToString(Alerts.serializer(), a))

    fun saveFired(s: Set<String>) {
        kv.putString(FIRED, Protocol.json.encodeToString(stringList, s.sorted()))
    }

    /** Low-battery warnings already shown (first, second); kept until the phone charges. */
    fun batteryWarned(): Pair<Boolean, Boolean> {
        val v = kv.getString(BATTERY_WARNED) ?: return false to false
        return (v == "1" || v == "2") to (v == "2")
    }

    fun saveBatteryWarned(first: Boolean, second: Boolean) {
        kv.putString(BATTERY_WARNED, if (second) "2" else if (first) "1" else null)
    }

    fun wipe() {
        kv.putAll(arrayOf(AGENT_ID, TODOS, ALERTS, FIRED, BATTERY_WARNED).associateWith { null })
    }

    /** Whether the notification permission prompt was already shown; survives [wipe]. */
    fun notifAsked(): Boolean = kv.getString(NOTIF_ASKED) == "1"

    fun markNotifAsked() = kv.putString(NOTIF_ASKED, "1")

    /** One commit per save; data from another agent must never leak into this one's reminders. */
    private fun save(agentId: String, key: String, json: String) {
        val w = LinkedHashMap<String, String?>()
        if (kv.getString(AGENT_ID) != agentId) {
            for (k in arrayOf(TODOS, ALERTS, FIRED)) w[k] = null
            w[AGENT_ID] = agentId
        }
        w[key] = json
        kv.putAll(w)
    }

    private fun <T> decode(key: String, ser: kotlinx.serialization.KSerializer<T>): T? {
        val raw = kv.getString(key) ?: return null
        return try {
            Protocol.json.decodeFromString(ser, raw)
        } catch (_: Exception) {
            null
        }
    }

    companion object {
        const val FILE = "reminders"
        private const val AGENT_ID = "agentId"
        private const val TODOS = "todos"
        private const val ALERTS = "alerts"
        private const val FIRED = "fired"
        private const val BATTERY_WARNED = "batteryWarned"
        private const val NOTIF_ASKED = "notifAsked"

        fun of(context: Context): ReminderStore =
            ReminderStore(PrefsKeyValue(context.applicationContext.getSharedPreferences(FILE, Context.MODE_PRIVATE)))
    }
}
