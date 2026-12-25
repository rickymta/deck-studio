package io.github.rickymta.deckstudio.speaker

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import io.github.rickymta.deckstudio.AgentAddress
import io.github.rickymta.deckstudio.BuildConfig
import io.github.rickymta.deckstudio.ConnectActivity
import io.github.rickymta.deckstudio.DeviceIdentity
import io.github.rickymta.deckstudio.R
import io.github.rickymta.deckstudio.net.AgentFinder
import io.github.rickymta.deckstudio.net.DeckConnection
import io.github.rickymta.deckstudio.net.ReconnectPolicy
import io.github.rickymta.deckstudio.net.Scheduler
import io.github.rickymta.deckstudio.pairing.AgentSession
import io.github.rickymta.deckstudio.pairing.AgentStore
import io.github.rickymta.deckstudio.pairing.PrefsAgentStore
import io.github.rickymta.deckstudio.protocol.Layout
import io.github.rickymta.deckstudio.protocol.Screen
import io.github.rickymta.deckstudio.protocol.SpeakerFormat
import io.github.rickymta.deckstudio.protocol.Welcome
import java.util.concurrent.TimeUnit
import okhttp3.OkHttpClient

/**
 * Plays the computer's sound, also with the screen off or another app in front. Runs from
 * [Speaker.toggle] until [SpeakerLogic] is off, with a connection of its own to `/audio`.
 */
class SpeakerService : Service() {
    private val client = OkHttpClient.Builder()
        .pingInterval(0, TimeUnit.SECONDS)
        .connectTimeout(5, TimeUnit.SECONDS)
        .build()
    private val handler = Handler(Looper.getMainLooper())
    private lateinit var store: AgentStore
    private lateinit var session: AgentSession
    private lateinit var logic: SpeakerLogic
    private lateinit var audio: AudioManager
    private lateinit var wakeLock: PowerManager.WakeLock
    private lateinit var wifiLock: WifiManager.WifiLock

    private var lastStartId = 0
    private var conn: DeckConnection? = null

    /** Bumped for every connection; callbacks of an older one are dropped. */
    @Volatile private var generation = 0
    @Volatile private var player: PcmPlayer? = null

    /** When the agent was last heard (elapsedRealtime). */
    @Volatile private var lastHeard = 0L

    /** 1, or less while another app has the sound for a moment. */
    private var gain = 1f
    private var focus: AudioFocusRequest? = null

    private val scheduler = object : Scheduler {
        private var pending: Runnable? = null
        override fun post(delayMs: Long, action: Runnable) {
            cancel()
            pending = action
            handler.postDelayed(action, delayMs)
        }

        override fun cancel() {
            pending?.let(handler::removeCallbacks)
            pending = null
        }
    }

    private val pinger = object : Runnable {
        override fun run() {
            if (SystemClock.elapsedRealtime() - lastHeard > SILENCE_MS) {
                conn?.abort() // the network is gone without a word; onClosed follows
                return
            }
            conn?.ping()
            handler.postDelayed(this, PING_MS)
        }
    }

    /** The network can also vanish before there is a session to ping. */
    private val connectTimeout = Runnable { conn?.abort() }

    /** Headphones unplugged: do not go on out loud, like every other player. */
    private val unplugged = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = logic.stop()
    }

    private val onFocus = AudioManager.OnAudioFocusChangeListener { change ->
        when (change) {
            AudioManager.AUDIOFOCUS_LOSS -> logic.stop(SpeakerProblem.BUSY)
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> setGain(0f)
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> setGain(DUCKED)
            AudioManager.AUDIOFOCUS_GAIN -> setGain(1f)
        }
    }

    private inner class ConnListener(private val gen: Int) : DeckConnection.Listener {
        private fun onMain(action: () -> Unit) {
            handler.post { if (gen == generation) action() }
        }

        override fun onWelcome(m: Welcome) = onMain {
            if (session.onWelcome(m.agentId, m.agentName) == AgentSession.WelcomeResult.WrongAgent) {
                logic.stop(SpeakerProblem.NOT_PAIRED)
            }
        }

        override fun onSpeaker(m: SpeakerFormat) = onMain {
            if (m.channels !in 1..2 || m.sampleRate !in 8_000..192_000 || m.frameMs !in 1..100) {
                return@onMain logic.stop(SpeakerProblem.PLAYER)
            }
            player?.close()
            player = PcmPlayer(m.sampleRate, m.channels, m.frameMs) {
                onMain { logic.stop(SpeakerProblem.PLAYER) }
            }.also {
                it.gain = gain
                it.start()
            }
            handler.removeCallbacks(connectTimeout)
            lastHeard = SystemClock.elapsedRealtime()
            handler.removeCallbacks(pinger)
            handler.post(pinger)
            logic.onStreaming()
        }

        override fun onAudio(message: ByteArray) {
            if (gen != generation) return
            lastHeard = SystemClock.elapsedRealtime()
            player?.offer(message)
        }

        override fun onLatency(ms: Long) {
            lastHeard = SystemClock.elapsedRealtime()
        }

        override fun onSpeakerStop() = onMain { logic.stop(SpeakerProblem.DISCONNECTED) }

        override fun onServerError(code: String, message: String) = onMain {
            if (code == "unavailable") logic.stop(SpeakerProblem.UNAVAILABLE)
        }

        override fun onAuthRejected(code: String) = onMain {
            logic.stop(if (code == "unsupportedProtocol") SpeakerProblem.OUTDATED else SpeakerProblem.NOT_PAIRED)
        }

        override fun onClosed(reason: String) = onMain {
            if (reason == DeckConnection.NO_ENDPOINT) return@onMain logic.stop(SpeakerProblem.OUTDATED)
            drop()
            logic.onClosed()
        }

        override fun onPaired(agentId: String, token: ByteArray) = Unit // never pairs
        override fun onLayout(m: Layout) = Unit
    }

    @Suppress("DEPRECATION") // WIFI_MODE_FULL_HIGH_PERF: its successor only works with the screen on
    override fun onCreate() {
        super.onCreate()
        store = PrefsAgentStore(getSharedPreferences(PrefsAgentStore.FILE, MODE_PRIVATE))
        session = AgentSession(store, null)
        audio = getSystemService(Context.AUDIO_SERVICE) as AudioManager
        wakeLock = (getSystemService(Context.POWER_SERVICE) as PowerManager)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "deckstudio:speaker")
            .apply { setReferenceCounted(false) }
        wifiLock = (applicationContext.getSystemService(Context.WIFI_SERVICE) as WifiManager)
            .createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "deckstudio:speaker")
            .apply { setReferenceCounted(false) }
        logic = SpeakerLogic(
            ReconnectPolicy(),
            scheduler,
            AgentFinder(this),
            agent = { store.load()?.let { it.agentId to (it.host to it.port) } },
            candidate = session::offerCandidate,
            clock = SystemClock::elapsedRealtime,
            dial = ::dial,
            hangUp = ::hangUp,
            onStatus = ::onStatus,
        )
        Speaker.stopper = { logic.stop() }
        registerReceiver(unplugged, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        lastStartId = startId
        // Android wants this after every start, also when there is nothing to do.
        showForeground(logic.status)
        when {
            intent?.action == ACTION_STOP -> logic.stop()
            logic.status.state == SpeakerState.OFF -> begin()
        }
        if (logic.status.state == SpeakerState.OFF) finish()
        return START_NOT_STICKY
    }

    @SuppressLint("WakelockTimeout") // held exactly while the speaker is on; SpeakerLogic gives up by itself
    private fun begin() {
        if (!requestFocus()) return Speaker.publish(SpeakerStatus(SpeakerState.OFF, SpeakerProblem.BUSY))
        gain = 1f
        wakeLock.acquire()
        wifiLock.acquire()
        logic.start()
    }

    private fun onStatus(s: SpeakerStatus) {
        Speaker.publish(s)
        if (s.state == SpeakerState.OFF) finish() else showForeground(s)
    }

    /** Off: gives everything back. A start that is already on its way keeps the service alive. */
    private fun finish() {
        release()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            stopForeground(STOP_FOREGROUND_REMOVE)
        } else {
            @Suppress("DEPRECATION")
            stopForeground(true)
        }
        stopSelf(lastStartId)
    }

    private fun release() {
        abandonFocus()
        if (wakeLock.isHeld) wakeLock.release()
        if (wifiLock.isHeld) wifiLock.release()
    }

    override fun onDestroy() {
        logic.stop()
        release()
        Speaker.stopper = null
        unregisterReceiver(unplugged)
        handler.removeCallbacksAndMessages(null)
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    // ------------------------------------------------------------ connection

    private fun dial() {
        hangUp()
        val gen = generation
        // Read again every time: the deck may have learned a new address or paired again.
        val (host, port) = session.address() ?: return notPaired()
        val credentials = session.credentials(Build.MODEL) ?: return notPaired()
        val dm = resources.displayMetrics
        try {
            conn = DeckConnection(
                client,
                AgentAddress.wsUrl(host, port, "audio"),
                DeviceIdentity.deviceId(this),
                BuildConfig.VERSION_NAME,
                Screen(dm.widthPixels, dm.heightPixels),
                credentials,
                ConnListener(gen),
            ).also { it.connect() }
            handler.postDelayed(connectTimeout, CONNECT_MS)
        } catch (_: IllegalArgumentException) { // unusable stored address
            notPaired()
        }
    }

    /** Posted: [SpeakerLogic] is in the middle of dialing. */
    private fun notPaired() {
        handler.post { logic.stop(SpeakerProblem.NOT_PAIRED) }
    }

    private fun hangUp() {
        generation++
        conn?.close()
        drop()
    }

    private fun drop() {
        conn = null
        handler.removeCallbacks(connectTimeout)
        handler.removeCallbacks(pinger)
        player?.close()
        player = null
        lastHeard = SystemClock.elapsedRealtime()
    }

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

    // ---------------------------------------------------------- notification

    private fun showForeground(s: SpeakerStatus) {
        val n = notification(s)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(NOTIFICATION_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        } else {
            startForeground(NOTIFICATION_ID, n)
        }
    }

    private fun notification(s: SpeakerStatus): Notification {
        val immutable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) PendingIntent.FLAG_IMMUTABLE else 0
        val flags = PendingIntent.FLAG_UPDATE_CURRENT or immutable
        val open = Intent(this, ConnectActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        val stop = Intent(this, SpeakerService::class.java).setAction(ACTION_STOP)
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            (getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).createNotificationChannel(
                NotificationChannel(CHANNEL, "Speaker", NotificationManager.IMPORTANCE_LOW),
            )
            Notification.Builder(this, CHANNEL)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this).setPriority(Notification.PRIORITY_LOW)
        }
        @Suppress("DEPRECATION") // Action.Builder with an Icon needs API 23
        return builder
            .setSmallIcon(R.drawable.ic_stat_deck)
            .setContentTitle("Phone speaker")
            .setContentText(if (s.state == SpeakerState.OFF) "" else s.text)
            .setContentIntent(PendingIntent.getActivity(this, NOTIFICATION_ID, open, flags))
            .setOngoing(true)
            .setShowWhen(false)
            .addAction(
                Notification.Action.Builder(
                    R.drawable.ic_stat_deck, "Stop", PendingIntent.getService(this, NOTIFICATION_ID, stop, flags),
                ).build(),
            )
            .build()
    }

    private companion object {
        const val ACTION_STOP = "io.github.rickymta.deckstudio.SPEAKER_STOP"
        const val CHANNEL = "speaker"
        const val NOTIFICATION_ID = 3001
        const val PING_MS = 2000L

        /** Without a pong or a frame for this long the connection is dead. */
        const val SILENCE_MS = 6000L

        /** From dialing to the first sound message, at most. */
        const val CONNECT_MS = 15_000L
        const val DUCKED = 0.25f
    }
}
