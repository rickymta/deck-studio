package io.github.rickymta.deckstudio.webcam

import android.Manifest
import io.github.rickymta.deckstudio.capture.CaptureControl

/** The phone as the computer's webcam. */
object Webcam : CaptureControl<WebcamStatus>(
    WebcamStatus.OFF, WebcamService::class.java, Manifest.permission.CAMERA, 8, WebcamService.CHANNEL,
    "Allow the camera for DeckStudio in Android's settings",
) {
    /** Set by the running [WebcamService]. */
    internal var flipper: (() -> Unit)? = null

    /** Front instead of back and the other way round. */
    fun flip() {
        flipper?.invoke()
    }
}
