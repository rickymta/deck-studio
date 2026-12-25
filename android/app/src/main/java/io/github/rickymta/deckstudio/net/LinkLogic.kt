package io.github.rickymta.deckstudio.net

enum class LinkState { OFF, CONNECTING, ON, RECONNECTING }

/**
 * On, off and everything between for a connection next to the deck's own: dials until told to
 * stop, or until it is pointless. Main thread only. [P] says why it turned itself off. [dial] opens
 * a connection, [hangUp] drops the current one without a further [onClosed].
 */
class LinkLogic<P : Any>(
    private val policy: ReconnectPolicy,
    scheduler: Scheduler,
    discovery: AgentDiscovery,
    agent: () -> Pair<String, Pair<String, Int>>?,
    candidate: (String, Int) -> Unit,
    private val clock: () -> Long,
    private val dial: () -> Unit,
    private val hangUp: () -> Unit,
    /** The problem reported after [giveUpMs] without the computer. */
    private val gaveUp: P,
    private val giveUpMs: Long,
    private val onStatus: (LinkState, P?) -> Unit,
) {
    var state = LinkState.OFF
        private set

    /** The last moment it worked. */
    private var lastGood = 0L

    private val loop = ReconnectLoop(
        policy, scheduler, discovery, agent, candidate,
        dial = { if (state != LinkState.OFF) dial() },
        onWaiting = {},
    )

    /** Turns it on. While it waits for its next attempt: tries now. */
    fun start() {
        if (state == LinkState.RECONNECTING) {
            loop.cancel()
            return dial()
        }
        if (state != LinkState.OFF) return
        policy.onConnected() // a fresh schedule
        lastGood = clock()
        show(LinkState.CONNECTING)
        dial()
    }

    /** Off for good, by the user or because of [problem]. */
    fun stop(problem: P? = null) {
        if (state == LinkState.OFF) return
        loop.cancel()
        hangUp()
        show(LinkState.OFF, problem)
    }

    /** The agent accepted the phone and the stream can run. */
    fun onStreaming() {
        if (state == LinkState.OFF) return
        policy.onConnected()
        show(LinkState.ON)
    }

    fun onClosed() {
        if (state == LinkState.OFF) return
        val worked = state == LinkState.ON
        if (worked) lastGood = clock()
        if (clock() - lastGood >= giveUpMs) return stop(gaveUp)
        show(LinkState.RECONNECTING)
        loop.onClosed(worked)
    }

    private fun show(next: LinkState, problem: P? = null) {
        state = next
        onStatus(next, problem)
    }
}
