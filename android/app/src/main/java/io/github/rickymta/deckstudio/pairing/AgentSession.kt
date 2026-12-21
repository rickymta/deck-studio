package io.github.rickymta.deckstudio.pairing

import io.github.rickymta.deckstudio.net.Credentials

/**
 * Pure state of "which credentials do I connect with and are they talking to the right agent".
 * A pairing secret is single-use: once [onPaired] stores the token, [credentials] only ever
 * returns [Credentials.Paired]. Listener callbacks come from OkHttp threads, hence `@Synchronized`.
 */
class AgentSession(private val store: AgentStore, private var pending: PairingUri?) {
    sealed interface PairResult {
        data object Saved : PairResult
        data object WrongAgent : PairResult
    }

    sealed interface WelcomeResult {
        data object Ok : WelcomeResult
        data object WrongAgent : WelcomeResult
    }

    /** Address to dial: the QR's while pairing, otherwise the saved one. Null if nothing known. */
    @Synchronized
    fun address(): Pair<String, Int>? =
        pending?.let { it.host to it.port } ?: store.load()?.let { it.host to it.port }

    @Synchronized
    fun credentials(deviceName: String): Credentials? {
        pending?.let { return Credentials.Pairing(it.secret, deviceName) }
        return store.load()?.let { Credentials.Paired(it.token) }
    }

    /** Persists the new agent only when the `paired` agentId equals the QR's `fp`. */
    @Synchronized
    fun onPaired(agentId: String, token: ByteArray): PairResult {
        val p = pending ?: return PairResult.WrongAgent
        if (agentId != p.agentId) return PairResult.WrongAgent
        store.save(SavedAgent(agentId, p.host, p.port, token, null))
        pending = null
        return PairResult.Saved
    }

    @Synchronized
    fun onWelcome(agentId: String, agentName: String): WelcomeResult {
        val saved = store.load() ?: return WelcomeResult.WrongAgent
        if (saved.agentId != agentId) return WelcomeResult.WrongAgent
        if (saved.agentName != agentName) store.save(saved.copy(agentName = agentName))
        return WelcomeResult.Ok
    }
}
