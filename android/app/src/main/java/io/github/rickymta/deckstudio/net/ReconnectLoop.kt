package io.github.rickymta.deckstudio.net

interface Scheduler {
    fun post(delayMs: Long, action: Runnable)
    fun cancel()
}

interface AgentDiscovery {
    /** [callback] fires exactly once (result, or null on timeout) unless [stop] is called first. */
    fun find(agentId: String, timeoutMs: Long, callback: (FoundService?) -> Unit)
    fun stop()
}

/**
 * Decides when to dial again. After a failed attempt it either waits out the backoff delay, or
 * (when [ReconnectPolicy.shouldDiscover]) runs an mDNS search and holds the timer: it dials when
 * the search ends, at the candidate address if the agent was found elsewhere, else at the stored one
 * (the candidate is saved only after the agent authenticates there).
 */
class ReconnectLoop(
    private val policy: ReconnectPolicy,
    private val scheduler: Scheduler,
    private val discovery: AgentDiscovery,
    private val agent: () -> Pair<String, Pair<String, Int>>?, // agentId to (host, port)
    /** Offers the discovered address as an unauthenticated candidate; it is never persisted here. */
    private val candidate: (String, Int) -> Unit,
    private val dial: () -> Unit,
    private val onWaiting: (attempt: Int) -> Unit,
) {
    /** The connection ended. [welcomed]: it had worked, so this drop is not a failed attempt. */
    fun onClosed(welcomed: Boolean) {
        cancel()
        val delay = if (welcomed) policy.firstDelayMs() else policy.nextDelayMs()
        onWaiting(policy.failures() + 1)
        val known = agent()
        if (!welcomed && policy.shouldDiscover() && known != null) {
            val (id, addr) = known
            discovery.find(id, DISCOVERY_MS) { found ->
                if (found != null && (found.host to found.port) != addr) candidate(found.host, found.port)
                dial()
            }
        } else {
            scheduler.post(delay, Runnable { dial() })
        }
    }

    fun cancel() {
        scheduler.cancel()
        discovery.stop()
    }

    companion object {
        const val DISCOVERY_MS = 5000L
    }
}
