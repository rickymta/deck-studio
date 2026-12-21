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

    /** mDNS result not yet proven by a `welcome`; dialed once, never written to the store directly. */
    private var candidate: Pair<String, Int>? = null

    /** The candidate being dialed right now; persisted only if the agent welcomes us there. */
    private var dialed: Pair<String, Int>? = null

    /** A LAN peer can advertise any agent id, so a discovered address is only a dial hint. */
    @Synchronized
    fun offerCandidate(host: String, port: Int) {
        candidate = host to port
    }

    /**
     * Address to dial: the QR's while pairing, else a discovered candidate (used for this one
     * attempt), else the saved one. Null if nothing known.
     */
    @Synchronized
    fun address(): Pair<String, Int>? {
        dialed = null
        pending?.let { return it.host to it.port }
        candidate?.let {
            candidate = null
            dialed = it
            return it
        }
        return store.load()?.let { it.host to it.port }
    }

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
        val address = dialed
        dialed = null
        var updated = saved
        if (updated.agentName != agentName) updated = updated.copy(agentName = agentName)
        if (address != null && address != (saved.host to saved.port)) {
            updated = updated.copy(host = address.first, port = address.second)
        }
        if (updated != saved) store.save(updated)
        return WelcomeResult.Ok
    }
}
