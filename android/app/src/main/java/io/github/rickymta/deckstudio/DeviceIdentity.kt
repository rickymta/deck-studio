package io.github.rickymta.deckstudio

import android.content.Context
import java.util.UUID

object DeviceIdentity {
    private const val KEY = "deviceId"

    fun deviceId(context: Context): String {
        val prefs = context.getSharedPreferences(Prefs.NAME, Context.MODE_PRIVATE)
        prefs.getString(KEY, null)?.let { return it }
        val id = UUID.randomUUID().toString()
        prefs.edit().putString(KEY, id).apply()
        return id
    }
}

object Prefs {
    const val NAME = "deckstudio"
    const val HOST = "host"
    const val PORT = "port"
}
