package io.github.rickymta.deckstudio.speaker

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import io.github.rickymta.deckstudio.net.LinkService
import io.github.rickymta.deckstudio.net.LinkState
import io.github.rickymta.deckstudio.net.SideLink
import io.github.rickymta.deckstudio.protocol.SpeakerFormat

/**
 * Plays the computer's sound, also with the screen off or another app in front. Runs from
 * [Speaker.toggle] until its [SideLink] to `/audio` is off.
 */
class SpeakerService : LinkService(
    "speaker", "Phone speaker", NOTIFICATION_ID, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK,
) {
    private val handler = Handler(Looper.getMainLooper())
    private lateinit var link: SpeakerLink
    private lateinit var audio: AudioManager

    @Volatile private var player: PcmPlayer? = null

    /** 1, or less while another app has the sound for a moment. */
    private var gain = 1f
    private var focus: AudioFocusRequest? = null

    /** Headphones unplugged: do not go on out loud, like every other player. */
    private val unplugged = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = link.stop()
    }

    private val onFocus = AudioManager.OnAudioFocusChangeListener { change ->
        when (change) {
            AudioManager.AUDIOFOCUS_LOSS -> link.stop(SpeakerProblem.BUSY)
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> setGain(0f)
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> setGain(DUCKED)
            AudioManager.AUDIOFOCUS_GAIN -> setGain(1f)
        }
    }

    private inner class SpeakerLink : SideLink<SpeakerProblem>(
        this@SpeakerService, "audio",
        Problems(
            SpeakerProblem.NOT_PAIRED, SpeakerProblem.OUTDATED, SpeakerProblem.UNAVAILABLE, SpeakerProblem.GAVE_UP,
        ),
        GIVE_UP_MS,
    ) {
        override fun onSpeaker(m: SpeakerFormat) {
            if (m.channels !in 1..2 || m.sampleRate !in 8_000..192_000 || m.frameMs !in 1..100) {
                return stop(SpeakerProblem.PLAYER)
            }
            player?.close()
            val c = conn
            player = PcmPlayer(m.sampleRate, m.channels, m.frameMs) {
                onMain { if (c === conn) stop(SpeakerProblem.PLAYER) }
            }.also {
                it.gain = gain
                it.start()
            }
            streaming()
        }

        override fun onData(message: ByteArray) {
            player?.offer(message)
        }

        override fun onSpeakerStop() = stop(SpeakerProblem.DISCONNECTED)

        override fun onDropped() {
            player?.close()
            player = null
        }

        override fun onStatus(state: LinkState, problem: SpeakerProblem?) {
            val s = SpeakerStatus(state, problem)
            Speaker.publish(s)
            if (state == LinkState.OFF) finish() else showForeground(s.text)
        }
    }

    override fun onCreate() {
        super.onCreate()
        audio = getSystemService(Context.AUDIO_SERVICE) as AudioManager
        link = SpeakerLink()
        Speaker.stopper = { link.stop() }
        registerReceiver(unplugged, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        lastStartId = startId
        // Android wants this after every start, also when there is nothing to do.
        showForeground(if (link.state == LinkState.OFF) "" else Speaker.status.text)
        when {
            intent?.action == ACTION_STOP -> link.stop()
            link.state == LinkState.OFF -> begin()
        }
        if (link.state == LinkState.OFF) finish()
        return START_NOT_STICKY
    }

    private fun begin() {
        if (!requestFocus()) return Speaker.publish(SpeakerStatus(LinkState.OFF, SpeakerProblem.BUSY))
        gain = 1f
        stayAwake()
        link.start()
    }

    private fun finish() {
        abandonFocus()
        leave()
    }

    override fun onDestroy() {
        link.stop()
        abandonFocus()
        letSleep()
        Speaker.stopper = null
        unregisterReceiver(unplugged)
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    // ----------------------------------------------------------- audio focus

    private fun setGain(g: Float) {
        gain = g
        player?.gain = g
    }

    private fun requestFocus(): Boolean {
        val result = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val attributes = AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build()
            val request = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                .setAudioAttributes(attributes)
                .setOnAudioFocusChangeListener(onFocus, handler)
                .build()
            focus = request
            audio.requestAudioFocus(request)
        } else {
            @Suppress("DEPRECATION")
            audio.requestAudioFocus(onFocus, AudioManager.STREAM_MUSIC, AudioManager.AUDIOFOCUS_GAIN)
        }
        return result == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
    }

    private fun abandonFocus() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            focus?.let(audio::abandonAudioFocusRequest)
            focus = null
        } else {
            @Suppress("DEPRECATION")
            audio.abandonAudioFocus(onFocus)
        }
    }

    private companion object {
        const val NOTIFICATION_ID = 3001
        const val DUCKED = 0.25f
        const val GIVE_UP_MS = 10 * 60_000L
    }
}
