package io.github.rickymta.deckstudio.microphone

import io.github.rickymta.deckstudio.capture.CaptureStatus
import io.github.rickymta.deckstudio.net.LinkState

/** Why the microphone turned itself off. */
enum class MicrophoneProblem(val text: String) {
    NOT_PAIRED("Pair this phone again"),
    OUTDATED("Update DeckStudio on the computer"),
    UNAVAILABLE("The microphone does not run on the computer"),
    STOPPED("Microphone stopped by the computer"),
    GAVE_UP("Microphone off: computer not found"),
    TAKEN("Microphone off: a call or another app is using it"),
    MICROPHONE("This phone's microphone does not work here"),
    NO_PERMISSION("DeckStudio may not use the microphone"),
    HIDDEN("Microphone off: allow notifications to keep it on in the background"),
}

data class MicrophoneStatus(
    override val state: LinkState,
    val problem: MicrophoneProblem? = null,
) : CaptureStatus {
    override val problemText get() = problem?.text

    override val text: String
        get() = when (state) {
            LinkState.OFF -> problem?.text.orEmpty()
            LinkState.CONNECTING -> "Connecting microphone…"
            LinkState.RECONNECTING -> "Microphone paused, reconnecting…"
            LinkState.ON -> "Microphone is on"
        }

    companion object {
        val OFF = MicrophoneStatus(LinkState.OFF)
    }
}
