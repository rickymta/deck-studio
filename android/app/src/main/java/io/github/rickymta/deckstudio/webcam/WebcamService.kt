package io.github.rickymta.deckstudio.webcam

import android.content.Context
import android.content.pm.ServiceInfo
import android.hardware.camera2.CameraManager
import android.os.Handler
import android.os.SystemClock
import android.view.OrientationEventListener
import android.view.Surface
import android.view.WindowManager
import io.github.rickymta.deckstudio.capture.CaptureService
import io.github.rickymta.deckstudio.net.LinkState
import io.github.rickymta.deckstudio.net.PromptSockets
import io.github.rickymta.deckstudio.net.SideLink
import okhttp3.OkHttpClient

/**
 * Sends this phone's camera to `/plugin/webcam`. The camera itself is on only while
 * the computer is connected and has said what it wants.
 */
class WebcamService : CaptureService(
    CHANNEL, "Phone camera", NOTIFICATION_ID, ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA, Webcam,
) {
    private lateinit var webcam: WebcamLink
    override val link: SideLink<WebcamProblem> get() = webcam
    private lateinit var tilt: OrientationEventListener

    /** Camera, encoder and [WebcamLink.stream] live on this thread. */
    private val camera = Handler(thread.looper)

    /** How far the phone is turned clockwise from its natural position. */
    private var held = 0

    private inner class WebcamLink : SideLink<WebcamProblem>(
        this@WebcamService, "plugin/webcam",
        Problems(WebcamProblem.NOT_PAIRED, WebcamProblem.OUTDATED, WebcamProblem.UNAVAILABLE, WebcamProblem.GAVE_UP),
        GIVE_UP_MS,
        OkHttpClient.Builder().socketFactory(PromptSockets(SEND_BUFFER)),
    ) {
        private val manager = getSystemService(Context.CAMERA_SERVICE) as CameraManager
        private val wanted = WantedCamera()

        /** What [stream] was started with; null while it is off. */
        private var running: CameraSettings? = null

        /** Of the current connection, so that each one starts with the format. */
        private var sender: PictureSender? = null

        /** On the thread of [camera]. */
        private var stream: CameraStream? = null

        override fun onData(message: ByteArray) {
            val command = WebcamProtocol.decode(message) ?: return
            onMain {
                when (command) {
                    is WebcamCommand.Settings -> {
                        streaming()
                        run(wanted.fromComputer(command.settings))
                    }
                    WebcamCommand.KeyFrame -> askKeyFrame()
                    WebcamCommand.Stop -> stop(WebcamProblem.STOPPED)
                }
            }
        }

        private fun askKeyFrame() {
            camera.post { stream?.askKeyFrame() }
        }

        fun flip() {
            if (running != null) wanted.flip()?.let(::run)
        }

        fun turned(held: Int) {
            camera.post { stream?.turned(held) }
        }

        private fun run(next: CameraSettings) {
            val now = running
            running = next
            when {
                next == now -> Unit
                next == now?.copy(bitrate = next.bitrate) -> camera.post { stream?.setBitrate(next.bitrate) }
                else -> open(next)
            }
        }

        private fun open(next: CameraSettings) {
            val c = conn ?: return
            val to = sender ?: PictureSender(
                SystemClock::elapsedRealtime, c::queuedBytes, c::sendData, ::askKeyFrame,
            ).also { sender = it }
            val held = held
            camera.post {
                stream?.close()
                stream = CameraStream(
                    manager, next, held, camera, to,
                    onCamera = { facing, canFlip ->
                        onMain {
                            if (c === conn) Webcam.publish(WebcamStatus(LinkState.ON, facing = facing, canFlip = canFlip))
                        }
                    },
                    onProblem = { onMain { if (c === conn) stop(it) } },
                ).also { it.start() }
            }
        }

        override fun onDropped() {
            running = null
            sender = null
            camera.post {
                stream?.close()
                stream = null
            }
        }

        override fun onStatus(state: LinkState, problem: WebcamProblem?) {
            // Further settings of a running camera are no news.
            if (state == LinkState.ON && Webcam.status.state == LinkState.ON) return
            Webcam.publish(WebcamStatus(state, problem))
            if (state == LinkState.OFF) finish()
        }
    }

    override fun onCreate() {
        webcam = WebcamLink()
        held = heldByDisplay()
        tilt = object : OrientationEventListener(this) {
            override fun onOrientationChanged(degrees: Int) {
                val next = CameraChoice.held(held, degrees)
                if (next == held) return
                held = next
                webcam.turned(next)
            }
        }
        Webcam.flipper = { webcam.flip() }
        super.onCreate()
    }

    override fun publishRefused() = Webcam.publish(WebcamStatus(LinkState.OFF, WebcamProblem.NO_PERMISSION))

    override fun stopHidden() = webcam.stop(WebcamProblem.HIDDEN)

    override fun begin() {
        tilt.enable()
        super.begin()
    }

    override fun finish() {
        tilt.disable()
        super.finish()
    }

    override fun onDestroy() {
        tilt.disable()
        Webcam.flipper = null
        super.onDestroy()
    }

    /** Until the sensor says more: how the screen is turned. */
    @Suppress("DEPRECATION") // defaultDisplay: a service has no other display below API 30
    private fun heldByDisplay(): Int =
        when ((getSystemService(Context.WINDOW_SERVICE) as WindowManager).defaultDisplay.rotation) {
            Surface.ROTATION_90 -> 270
            Surface.ROTATION_180 -> 180
            Surface.ROTATION_270 -> 90
            else -> 0
        }

    companion object {
        const val CHANNEL = "camera"
        private const val NOTIFICATION_ID = 3002

        private const val SEND_BUFFER = 64 * 1024
    }
}
