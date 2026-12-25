package io.github.rickymta.deckstudio.webcam

import android.annotation.SuppressLint
import android.content.Context
import android.view.View
import io.github.rickymta.deckstudio.R
import io.github.rickymta.deckstudio.capture.CaptureBar
import io.github.rickymta.deckstudio.ui.BubblePlace

/** The [CaptureBar] of the camera, with a button to switch between front and back. */
@SuppressLint("ViewConstructor")
class CameraBar(context: Context, onStart: () -> Unit) : CaptureBar<WebcamStatus>(
    context, R.drawable.ic_camera, "Use this phone as a webcam", "Turn the camera off",
    "cameraPlace", BubblePlace(BubblePlace.Edge.TOP, 0.5f), Webcam, onStart,
) {
    private val flip = addButton(R.drawable.ic_flip, "Switch between front and back camera") { Webcam.flip() }

    override fun show(s: WebcamStatus) {
        flip.visibility = if (s.canFlip) View.VISIBLE else View.GONE
        super.show(s)
    }
}
