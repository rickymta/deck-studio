package io.github.rickymta.deckstudio.webcam

import io.github.rickymta.deckstudio.capture.CaptureStatus
import io.github.rickymta.deckstudio.net.LinkState

/** Why the camera turned itself off. */
enum class WebcamProblem(val text: String) {
    NOT_PAIRED("Pair this phone again"),
    OUTDATED("Update DeckStudio on the computer"),
    UNAVAILABLE("The webcam does not run on the computer"),
    STOPPED("Camera stopped by the computer"),
    GAVE_UP("Camera off: computer not found"),
    TAKEN("Camera off: another app is using it"),
    CAMERA("This phone's camera does not work here"),
    NO_PERMISSION("DeckStudio may not use the camera"),
    HIDDEN("Camera off: allow notifications to keep it on in the background"),
}

/** [facing] is the camera that runs, null while none does. */
data class WebcamStatus(
    override val state: LinkState,
    val problem: WebcamProblem? = null,
    val facing: Facing? = null,
    /** There is another camera to switch to. */
    val canFlip: Boolean = false,
) : CaptureStatus {
    override val problemText get() = problem?.text

    override val text: String
        get() = when (state) {
            LinkState.OFF -> problem?.text.orEmpty()
            LinkState.CONNECTING -> "Connecting camera…"
            LinkState.RECONNECTING -> "Camera paused, reconnecting…"
            LinkState.ON -> when (facing) {
                Facing.FRONT -> "Front camera is on"
                Facing.BACK -> "Back camera is on"
                null -> "Camera is on"
            }
        }

    companion object {
        val OFF = WebcamStatus(LinkState.OFF)
    }
}
