package io.github.rickymta.deckstudio.webcam

import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.hardware.camera2.CameraManager
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.os.SystemClock
import android.util.Log
import android.view.OrientationEventListener
import android.view.Surface
import android.view.WindowManager
import io.github.rickymta.deckstudio.net.LinkService
import io.github.rickymta.deckstudio.net.LinkState
import io.github.rickymta.deckstudio.net.SideLink
import java.net.InetAddress
import java.net.Socket
import javax.net.SocketFactory
import okhttp3.OkHttpClient

/**
 * Sends this phone's camera to the computer, also with another app in front. Runs from
 * [Webcam.request] until its [SideLink] to `/plugin/webcam` is off. The camera itself is on only while
 * the computer is connected and has said what it wants.
 */
class WebcamService : LinkService(
    CHANNEL, "Phone camera", NOTIFICATION_ID, ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA,
) {
    private lateinit var link: WebcamLink
    private lateinit var tilt: OrientationEventListener

    /** Camera, encoder and [WebcamLink.stream] live on this thread. */
    private val thread = HandlerThread("webcam").apply { start() }
    private val camera = Handler(thread.looper)

    /** How far the phone is turned clockwise from its natural position. */
    private var held = 0

    private inner class WebcamLink : SideLink<WebcamProblem>(
        this@WebcamService, "plugin/webcam",
        Problems(WebcamProblem.NOT_PAIRED, WebcamProblem.OUTDATED, WebcamProblem.UNAVAILABLE, WebcamProblem.GAVE_UP),
        GIVE_UP_MS,
        OkHttpClient.Builder().socketFactory(PromptSockets),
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
        super.onCreate()
        link = WebcamLink()
        held = heldByDisplay()
        tilt = object : OrientationEventListener(this) {
            override fun onOrientationChanged(degrees: Int) {
                val next = CameraChoice.held(held, degrees)
                if (next == held) return
                held = next
                link.turned(next)
            }
        }
        Webcam.stopper = { link.stop() }
        Webcam.flipper = { link.flip() }
        Webcam.hider = { link.stop(WebcamProblem.HIDDEN) }
        stopListening = Webcam.listen { if (it.state != LinkState.OFF) showForeground(it.text) }
    }

    private var stopListening: (() -> Unit)? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        lastStartId = startId
        try {
            // Android wants this after every start, also when there is nothing to do.
            showForeground(Webcam.status.text)
        } catch (e: RuntimeException) { // from Android 12 on: not on screen, or no permission
            Log.w("WebcamService", "not allowed to run", e)
            link.stop()
            stopSelf(startId)
            return START_NOT_STICKY
        }
        if (intent?.action == ACTION_STOP) link.stop() else begin()
        if (link.state == LinkState.OFF) finish()
        return START_NOT_STICKY
    }

    private fun begin() {
        if (!Webcam.mayUseCamera(this)) {
            return Webcam.publish(WebcamStatus(LinkState.OFF, WebcamProblem.NO_PERMISSION))
        }
        stayAwake()
        tilt.enable()
        link.start()
    }

    private fun finish() {
        tilt.disable()
        leave()
    }

    /** Swiped away: nobody expects the camera to stay on after that. */
    override fun onTaskRemoved(rootIntent: Intent?) = link.stop()

    override fun onDestroy() {
        link.stop()
        tilt.disable()
        letSleep()
        stopListening?.invoke()
        Webcam.stopper = null
        Webcam.flipper = null
        Webcam.hider = null
        thread.quitSafely() // after the close that link.stop() has posted
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    /** Until the sensor says more: how the screen is turned. */
    @Suppress("DEPRECATION") // defaultDisplay: a service has no other display below API 30
    private fun heldByDisplay(): Int =
        when ((getSystemService(Context.WINDOW_SERVICE) as WindowManager).defaultDisplay.rotation) {
            Surface.ROTATION_90 -> 270
            Surface.ROTATION_180 -> 180
            Surface.ROTATION_270 -> 90
            else -> 0
        }

    /**
     * Little room in the system's own send buffer: what waits there, [PictureSender] cannot see and
     * so cannot drop.
     */
    private object PromptSockets : SocketFactory() {
        override fun createSocket() = Socket().apply {
            tcpNoDelay = true
            sendBufferSize = 64 * 1024
        }

        // OkHttp uses the one above.
        override fun createSocket(host: String, port: Int) = throw UnsupportedOperationException()
        override fun createSocket(host: String, port: Int, local: InetAddress, localPort: Int) =
            throw UnsupportedOperationException()
        override fun createSocket(host: InetAddress, port: Int) = throw UnsupportedOperationException()
        override fun createSocket(host: InetAddress, port: Int, local: InetAddress, localPort: Int) =
            throw UnsupportedOperationException()
    }

    companion object {
        const val CHANNEL = "camera"
        private const val NOTIFICATION_ID = 3002

        /** Short: a camera that turns itself on again much later is a nasty surprise. */
        private const val GIVE_UP_MS = 60_000L
    }
}
