package io.github.rickymta.deckstudio.microphone

import android.content.Context
import android.content.pm.ServiceInfo
import android.media.AudioManager
import android.os.Handler
import android.os.SystemClock
import io.github.rickymta.deckstudio.capture.CaptureService
import io.github.rickymta.deckstudio.net.LinkState
import io.github.rickymta.deckstudio.net.PromptSockets
import io.github.rickymta.deckstudio.net.SideLink
import okhttp3.OkHttpClient

/**
 * Sends what this phone hears to `/plugin/microphone`. The microphone itself is on only while the
 * computer is connected and has said what it wants.
 */
class MicrophoneService : CaptureService(
    CHANNEL, "Phone microphone", NOTIFICATION_ID, ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE, Microphone,
) {
    private lateinit var microphone: MicrophoneLink
    override val link: SideLink<MicrophoneProblem> get() = microphone

    /** One stream after the other: each keeps the thread until it is closed. */
    private val recorder = Handler(thread.looper)

    private inner class MicrophoneLink : SideLink<MicrophoneProblem>(
        this@MicrophoneService, "plugin/microphone",
        Problems(
            MicrophoneProblem.NOT_PAIRED, MicrophoneProblem.OUTDATED, MicrophoneProblem.UNAVAILABLE,
            MicrophoneProblem.GAVE_UP,
        ),
        GIVE_UP_MS,
        OkHttpClient.Builder().socketFactory(PromptSockets(SoundSender.SEND_BUFFER)),
    ) {
        private val audio = getSystemService(Context.AUDIO_SERVICE) as AudioManager

        /** Of the current connection. */
        private var stream: MicrophoneStream? = null

        override fun onData(message: ByteArray) {
            val command = MicrophoneProtocol.decode(message) ?: return
            onMain {
                when (command) {
                    is MicrophoneCommand.Settings -> {
                        streaming()
                        run(command.noiseSuppression)
                    }
                    MicrophoneCommand.Stop -> stop(MicrophoneProblem.STOPPED)
                }
            }
        }

        private fun run(noiseSuppression: Boolean) {
            stream?.let {
                it.noiseSuppression = noiseSuppression
                return
            }
            val c = conn ?: return
            val sender = SoundSender(SystemClock::elapsedRealtime, c::queuedBytes, c::sendData)
            stream = MicrophoneStream(audio, sender, noiseSuppression) {
                onMain { if (c === conn) stop(it) }
            }.also(recorder::post)
        }

        override fun onDropped() {
            stream?.close()
            stream = null
        }

        override fun onStatus(state: LinkState, problem: MicrophoneProblem?) {
            Microphone.publish(MicrophoneStatus(state, problem))
            if (state == LinkState.OFF) finish()
        }
    }

    override fun onCreate() {
        microphone = MicrophoneLink()
        super.onCreate()
    }

    override fun publishRefused() =
        Microphone.publish(MicrophoneStatus(LinkState.OFF, MicrophoneProblem.NO_PERMISSION))

    override fun stopHidden() = microphone.stop(MicrophoneProblem.HIDDEN)

    companion object {
        const val CHANNEL = "microphone"
        private const val NOTIFICATION_ID = 3003
    }
}
