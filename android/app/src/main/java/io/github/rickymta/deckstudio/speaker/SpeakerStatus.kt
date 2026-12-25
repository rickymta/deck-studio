package io.github.rickymta.deckstudio.speaker

import io.github.rickymta.deckstudio.net.LinkState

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

data class SpeakerStatus(val state: LinkState, val problem: SpeakerProblem? = null) {
    val text: String
        get() = when (state) {
            LinkState.OFF -> problem?.text ?: "Tap to hear the computer"
            LinkState.CONNECTING -> "Connecting…"
            LinkState.ON -> "Playing computer sound"
            LinkState.RECONNECTING -> "Reconnecting…"
        }

    /** What a tap on the bubble does, for screen readers. */
    val button: String
        get() = when (state) {
            LinkState.ON -> "Pause sound"
            LinkState.OFF -> "Play sound"
            else -> "Stop connecting"
        }

    companion object {
        val OFF = SpeakerStatus(LinkState.OFF)
    }
}
