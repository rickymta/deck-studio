package io.github.rickymta.deckstudio.speaker

import io.github.rickymta.deckstudio.net.AgentDiscovery
import io.github.rickymta.deckstudio.net.ReconnectLoop
import io.github.rickymta.deckstudio.net.ReconnectPolicy
import io.github.rickymta.deckstudio.net.Scheduler

enum class SpeakerState { OFF, CONNECTING, ON, RECONNECTING }

/** Why the speaker turned itself off. */
enum class SpeakerProblem(val text: String) {
    NOT_PAIRED("Pair this phone again"),
    OUTDATED("Update DeckStudio on the computer"),
    UNAVAILABLE("Not available on this computer"),
    DISCONNECTED("Disconnected by the computer"),
    GAVE_UP("Computer not found"),
    BUSY("Another app is using the sound"),
    PLAYER("This phone cannot play the sound"),
}

data class SpeakerStatus(val state: SpeakerState, val problem: SpeakerProblem? = null) {
    val text: String
        get() = when (state) {
            SpeakerState.OFF -> problem?.text ?: "Tap to hear the computer"
            SpeakerState.CONNECTING -> "Connecting…"
            SpeakerState.ON -> "Playing computer sound"
            SpeakerState.RECONNECTING -> "Reconnecting…"
        }

    /** What a tap on the bubble does, for screen readers. */
    val button: String
        get() = when (state) {
            SpeakerState.ON -> "Pause sound"
            SpeakerState.OFF -> "Play sound"
            else -> "Stop connecting"
        }

    companion object {
        val OFF = SpeakerStatus(SpeakerState.OFF)
    }
}

/**
 * On, off and everything between: dials until told to stop, or until it is pointless. Main thread
 * only. [dial] opens a connection, [hangUp] drops the current one without a further [onClosed].
 */
class SpeakerLogic(
    private val policy: ReconnectPolicy,
    scheduler: Scheduler,
    discovery: AgentDiscovery,
    agent: () -> Pair<String, Pair<String, Int>>?,
    candidate: (String, Int) -> Unit,
    private val clock: () -> Long,
    private val dial: () -> Unit,
    private val hangUp: () -> Unit,
    private val onStatus: (SpeakerStatus) -> Unit,
) {
    var status = SpeakerStatus.OFF
        private set

    /** The last moment there was sound to be had. */
    private var lastGood = 0L

    private val loop = ReconnectLoop(
        policy, scheduler, discovery, agent, candidate,
        dial = { if (status.state != SpeakerState.OFF) dial() },
        onWaiting = {},
    )

    fun start() {
        if (status.state != SpeakerState.OFF) return
        policy.onConnected() // a fresh schedule
        lastGood = clock()
        show(SpeakerStatus(SpeakerState.CONNECTING))
        dial()
    }

    /** Off for good, by the user or because of [problem]. */
    fun stop(problem: SpeakerProblem? = null) {
        if (status.state == SpeakerState.OFF) return
        loop.cancel()
        hangUp()
        show(SpeakerStatus(SpeakerState.OFF, problem))
    }

    /** The agent accepted the phone and is about to send sound. */
    fun onStreaming() {
        if (status.state == SpeakerState.OFF) return
        policy.onConnected()
        show(SpeakerStatus(SpeakerState.ON))
    }

    fun onClosed() {
        if (status.state == SpeakerState.OFF) return
        val worked = status.state == SpeakerState.ON
        if (worked) lastGood = clock()
        if (clock() - lastGood >= GIVE_UP_MS) return stop(SpeakerProblem.GAVE_UP)
        show(SpeakerStatus(SpeakerState.RECONNECTING))
        loop.onClosed(worked)
    }

    private fun show(next: SpeakerStatus) {
        status = next
        onStatus(next)
    }

    companion object {
        const val GIVE_UP_MS = 10 * 60_000L
    }
}
