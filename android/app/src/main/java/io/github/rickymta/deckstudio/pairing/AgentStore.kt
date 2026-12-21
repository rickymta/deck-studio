package io.github.rickymta.deckstudio.pairing

import android.content.SharedPreferences
import io.github.rickymta.deckstudio.crypto.B64

/** The one agent this phone is paired with. [token] is a secret: never printed by [toString]. */
class SavedAgent(
    val agentId: String,
    val host: String,
    val port: Int,
    val token: ByteArray,
    val agentName: String?,
) {
    fun copy(host: String = this.host, port: Int = this.port, agentName: String? = this.agentName) =
        SavedAgent(agentId, host, port, token, agentName)

    override fun equals(other: Any?) = other is SavedAgent && agentId == other.agentId &&
        host == other.host && port == other.port && token.contentEquals(other.token) &&
        agentName == other.agentName

    override fun hashCode() = (((agentId.hashCode() * 31 + host.hashCode()) * 31 + port) * 31 +
        token.contentHashCode()) * 31 + (agentName?.hashCode() ?: 0)

    override fun toString() = "SavedAgent(agentId=$agentId, host=$host, port=$port, token=<redacted>)"
}

/** One agent per phone: [save] replaces whatever was stored (re-pairing). */
interface AgentStore {
    fun load(): SavedAgent?
    fun save(a: SavedAgent)

    /** Changes host/port only; the token and name are kept. No-op when nothing is saved. */
    fun updateAddress(host: String, port: Int)
    fun clear()
}

class MemoryAgentStore : AgentStore {
    private var agent: SavedAgent? = null
    override fun load() = agent
    override fun save(a: SavedAgent) { agent = a }
    override fun updateAddress(host: String, port: Int) { agent = agent?.copy(host = host, port = port) }
    override fun clear() { agent = null }
}

class PrefsAgentStore(private val prefs: SharedPreferences) : AgentStore {
    override fun load(): SavedAgent? {
        val id = prefs.getString(ID, null) ?: return null
        val host = prefs.getString(HOST, null) ?: return null
        val port = prefs.getInt(PORT, 0).takeIf { it in 1..65535 } ?: return null
        val token = prefs.getString(TOKEN, null)?.let { B64.decode(it) } ?: return null
        return SavedAgent(id, host, port, token, prefs.getString(NAME, null))
    }

    override fun save(a: SavedAgent) {
        prefs.edit()
            .putString(ID, a.agentId)
            .putString(HOST, a.host)
            .putInt(PORT, a.port)
            .putString(TOKEN, B64.encode(a.token))
            .putString(NAME, a.agentName)
            .commit() // synchronous: the token must survive process death right after onPaired
    }

    override fun updateAddress(host: String, port: Int) {
        if (load() == null) return
        prefs.edit().putString(HOST, host).putInt(PORT, port).apply()
    }

    override fun clear() {
        prefs.edit().clear().apply()
    }

    companion object {
        const val FILE = "deckstudio_agent"
        private const val ID = "agentId"
        private const val HOST = "host"
        private const val PORT = "port"
        private const val TOKEN = "token"
        private const val NAME = "agentName"
    }
}
