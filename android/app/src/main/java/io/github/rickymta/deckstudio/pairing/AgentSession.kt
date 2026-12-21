package io.github.rickymta.deckstudio.pairing

import io.github.rickymta.deckstudio.net.Credentials

/**
 * Pure state of "which credentials do I connect with and are they talking to the right agent".
 * A pairing secret is single-use: once [onPaired] stores the token, [credentials] only ever
 * returns [Credentials.Paired]. Listener callbacks come from OkHttp threads, hence `@Synchronized`.
 */
class AgentSession(private val store: AgentStore, private var pending: PairingUri?) {
    /** The QR whose secret was handed out; only it may complete a `paired`. */
    private var attempt: PairingUri? = null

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

    /**
     * The pairing secret is handed out at most once: whatever happens to that attempt (success,
     * pairingFailed, wrong agent, network drop) it is consumed, and later calls fall back to the
     * saved token. The user must scan a fresh QR to try again.
     */
    @Synchronized
    fun credentials(deviceName: String): Credentials? {
        pending?.let {
            pending = null
            attempt = it
            return Credentials.Pairing(it.secret, deviceName)
        }
        return store.load()?.let { Credentials.Paired(it.token) }
    }

    /** Persists the new agent only when the `paired` agentId equals the QR's `fp`. */
    @Synchronized
    fun onPaired(agentId: String, token: ByteArray): PairResult {
        val a = attempt ?: return PairResult.WrongAgent
        attempt = null
        if (agentId != a.agentId) return PairResult.WrongAgent
        store.save(SavedAgent(agentId, a.host, a.port, token, null))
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
