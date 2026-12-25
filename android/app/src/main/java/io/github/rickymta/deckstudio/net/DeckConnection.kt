package io.github.rickymta.deckstudio.net

import android.os.SystemClock
import io.github.rickymta.deckstudio.crypto.B64
import io.github.rickymta.deckstudio.crypto.FrameCipher
import io.github.rickymta.deckstudio.crypto.SessionCrypto
import io.github.rickymta.deckstudio.protocol.Agenda
import io.github.rickymta.deckstudio.protocol.Alerts
import io.github.rickymta.deckstudio.protocol.Auth
import io.github.rickymta.deckstudio.protocol.Battery
import io.github.rickymta.deckstudio.protocol.Cancel
import io.github.rickymta.deckstudio.protocol.Challenge
import io.github.rickymta.deckstudio.protocol.ClientMessage
import io.github.rickymta.deckstudio.protocol.DeckPage
import io.github.rickymta.deckstudio.protocol.ErrorMsg
import io.github.rickymta.deckstudio.protocol.Hello
import io.github.rickymta.deckstudio.protocol.Icon
import io.github.rickymta.deckstudio.protocol.IconGet
import io.github.rickymta.deckstudio.protocol.Layout
import io.github.rickymta.deckstudio.protocol.Media
import io.github.rickymta.deckstudio.protocol.MediaCmd
import io.github.rickymta.deckstudio.protocol.Panel
import io.github.rickymta.deckstudio.protocol.Paired
import io.github.rickymta.deckstudio.protocol.Ping
import io.github.rickymta.deckstudio.protocol.PluginMessage
import io.github.rickymta.deckstudio.protocol.Plugins
import io.github.rickymta.deckstudio.protocol.Pong
import io.github.rickymta.deckstudio.protocol.Press
import io.github.rickymta.deckstudio.protocol.Procs
import io.github.rickymta.deckstudio.protocol.Protocol
import io.github.rickymta.deckstudio.protocol.Release
import io.github.rickymta.deckstudio.protocol.Screen
import io.github.rickymta.deckstudio.protocol.SetLevel
import io.github.rickymta.deckstudio.protocol.Slides
import io.github.rickymta.deckstudio.protocol.SpeakerFormat
import io.github.rickymta.deckstudio.protocol.SpeakerStart
import io.github.rickymta.deckstudio.protocol.SpeakerStop
import io.github.rickymta.deckstudio.protocol.State
import io.github.rickymta.deckstudio.protocol.Stats
import io.github.rickymta.deckstudio.protocol.StatsHistory
import io.github.rickymta.deckstudio.protocol.Subscribe
import io.github.rickymta.deckstudio.protocol.TodoSet
import io.github.rickymta.deckstudio.protocol.Weather
import io.github.rickymta.deckstudio.protocol.WeatherClear
import io.github.rickymta.deckstudio.protocol.Welcome
import java.util.concurrent.atomic.AtomicBoolean
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okio.ByteString
import okio.ByteString.Companion.toByteString
import io.github.rickymta.deckstudio.protocol.Pair as PairMsg

/** How this connection proves itself to the agent. */
sealed interface Credentials {
    /** First connection after scanning a QR: sends `pair`, then continues with the derived token. */
    class Pairing(val secret: ByteArray, val deviceName: String) : Credentials

    /** Normal connection with the token saved at pairing time. */
    class Paired(val token: ByteArray) : Credentials
}

/**
 * Protocol v2 WebSocket client for one agent. Single-use: [connect] may be called once;
 * reconnecting means creating a new instance. Listener callbacks run on OkHttp's threads.
 *
 * Handshake (`pair`/`hello`/`challenge`/`auth`/handshake `error`) is plaintext JSON text frames;
 * from `welcome` (s2c frame 0) on, everything is an AES-256-GCM binary frame. press/release/ping
 * return false (sending nothing) until `welcome` has been received and after the socket closes.
 * Secrets and tokens are never logged.
 */
class DeckConnection(
    private val client: OkHttpClient,
    private val url: String,
    private val deviceId: String,
    private val appVersion: String,
    private val screen: Screen,
    private val credentials: Credentials,
    private val listener: Listener,
    private val clock: () -> Long = SystemClock::elapsedRealtime,
) {
    interface Listener {
        /** Called before `hello` is sent on the same connection, so the token can be saved first. */
        fun onPaired(agentId: String, token: ByteArray)
        fun onWelcome(m: Welcome)
        fun onLayout(m: Layout)
        fun onLatency(ms: Long)
        fun onServerError(code: String, message: String)
        /** pairingFailed, unknownDevice, authFailed or unsupportedProtocol; one onClosed follows. */
        fun onAuthRejected(code: String)
        fun onClosed(reason: String)
        fun onSlides(m: Slides) {}
        fun onStats(m: Stats) {}
        fun onStatsHistory(m: StatsHistory) {}
        fun onWeather(m: Weather) {}
        fun onWeatherClear() {}
        fun onAgenda(m: Agenda) {}
        fun onAlerts(m: Alerts) {}
        fun onIcon(m: Icon) {}
        fun onState(m: State) {}
        fun onPanel(m: Panel) {}
        fun onProcs(m: Procs) {}
        fun onMedia(m: Media) {}
        fun onSpeakerStart() {}

        fun onPlugins(m: Plugins) {}
        fun onPluginMessage(m: PluginMessage) {}

        // `/audio` only.
        fun onSpeaker(m: SpeakerFormat) {}
        fun onSpeakerStop() {}

        /** `/audio` and `/plugin/<id>`, as decrypted: [Protocol.DATA_FRAME], then the PCM or the plugin's data. */
        fun onData(message: ByteArray) {}
    }

    private enum class Stage { AWAIT_PAIRED, AWAIT_CHALLENGE, AWAIT_WELCOME, READY, CLOSED }

    @Volatile private var socket: WebSocket? = null
    @Volatile private var ready = false
    private val connected = AtomicBoolean(false)
    private val closedReported = AtomicBoolean(false)

    // Touched only from the socket listener thread, except where noted.
    @Volatile private var stage = Stage.AWAIT_CHALLENGE
    private var token: ByteArray? = null
    private var nonceC: ByteArray? = null
    private var s2c: FrameCipher? = null

    // Guards seal+send so counter order equals wire order.
    private val sendLock = Any()
    private var c2s: FrameCipher? = null

    fun connect() {
        check(connected.compareAndSet(false, true)) { "DeckConnection is single-use; create a new instance" }
        socket = client.newWebSocket(Request.Builder().url(url).build(), SocketListener())
    }

    fun press(buttonId: String, pageId: String? = null): Boolean = sendEncrypted(Press(buttonId, pageId))

    fun release(buttonId: String, pageId: String? = null): Boolean = sendEncrypted(Release(buttonId, pageId))

    fun ping(): Boolean = sendEncrypted(Ping(clock()))

    /** Tells the agent a touch turned into a swipe: it undoes the press instead of running it. */
    fun cancel(buttonId: String, pageId: String? = null): Boolean = sendEncrypted(Cancel(buttonId, pageId))

    /** Asks for the PNG of a face hash; false (nothing sent) until the encrypted session is up. */
    fun iconGet(hash: String): Boolean = sendEncrypted(IconGet(hash))

    /** Slider moved to [value] (0-100); the agent drops it if [pageId] is stale. */
    fun setLevel(buttonId: String, pageId: String? = null, value: Int): Boolean =
        sendEncrypted(SetLevel(buttonId, pageId, value))

    /** Every call sets both pushes: `stats` and `procs`. */
    fun subscribe(stats: Boolean, procs: Boolean = false): Boolean = sendEncrypted(Subscribe(stats, procs))

    fun deckPage(pageId: String?): Boolean = sendEncrypted(DeckPage(pageId))

    fun mediaCmd(cmd: String): Boolean = sendEncrypted(MediaCmd(cmd))

    fun todoSet(id: String, done: Boolean): Boolean = sendEncrypted(TodoSet(id, done))

    fun battery(pct: Int, charging: Boolean): Boolean = sendEncrypted(Battery(pct, charging))

    fun close() {
        socket?.close(1000, "bye")
    }

    /** Drops a connection that no longer answers; [Listener.onClosed] follows at once. */
    fun abort() {
        socket?.cancel()
    }

    /** `/plugin/<id>`: [message] is [Protocol.DATA_FRAME] followed by the plugin's data. */
    fun sendData(message: ByteArray): Boolean = seal(message)

    /** Bytes handed over that have not gone out yet. */
    fun queuedBytes(): Long = socket?.queueSize() ?: 0

    private fun sendEncrypted(m: ClientMessage): Boolean = seal(Protocol.encode(m).toByteArray(Charsets.UTF_8))

    private fun seal(plain: ByteArray): Boolean {
        if (!ready) return false
        synchronized(sendLock) {
            val cipher = c2s ?: return false
            return socket?.send(cipher.seal(plain).toByteString()) ?: false
        }
    }

    private fun reportClosed(reason: String) {
        ready = false
        stage = Stage.CLOSED
        if (closedReported.compareAndSet(false, true)) listener.onClosed(reason)
    }

    private fun violation(ws: WebSocket) {
        reportClosed("protocol violation")
        ws.cancel() // drop anything still in flight; nothing more may reach the listener
    }

    private fun sendHello(ws: WebSocket) {
        val n = SessionCrypto.randomBytes(NONCE_LEN)
        nonceC = n
        stage = Stage.AWAIT_CHALLENGE
        ws.send(Protocol.encode(Hello(Protocol.VERSION, deviceId, appVersion, screen, B64.encode(n))))
    }

    private inner class SocketListener : WebSocketListener() {
        override fun onOpen(webSocket: WebSocket, response: Response) {
            when (val c = credentials) {
                is Credentials.Paired -> {
                    token = c.token
                    sendHello(webSocket)
                }
                is Credentials.Pairing -> {
                    stage = Stage.AWAIT_PAIRED
                    val nonce = SessionCrypto.randomBytes(NONCE_LEN)
                    val proof = SessionCrypto.pairProof(c.secret, deviceId, nonce)
                    webSocket.send(
                        Protocol.encode(PairMsg(deviceId, c.deviceName, B64.encode(nonce), B64.encode(proof))),
                    )
                }
            }
        }

        override fun onMessage(webSocket: WebSocket, text: String) {
            // Plaintext is only legal in the handshake. The encrypted phase starts at welcome
            // (s2c #0), so a handshake `error` (e.g. authFailed) can still arrive after `auth`.
            if (stage == Stage.CLOSED) return
            if (stage == Stage.READY) return violation(webSocket)
            val m = Protocol.decodeServer(text)
            if (stage == Stage.AWAIT_WELCOME && m !is ErrorMsg) return violation(webSocket)
            when (m) {
                is ErrorMsg -> handshakeError(webSocket, m)
                is Paired -> onPairedMsg(webSocket, m)
                is Challenge -> onChallenge(webSocket, m)
                else -> violation(webSocket)
            }
        }

        private fun handshakeError(ws: WebSocket, m: ErrorMsg) {
            if (m.code in REJECTIONS) {
                listener.onAuthRejected(m.code)
            } else {
                listener.onServerError(m.code, m.message)
            }
            stage = Stage.CLOSED
            ws.close(1000, m.code)
        }

        private fun onPairedMsg(ws: WebSocket, m: Paired) {
            val c = credentials as? Credentials.Pairing
            if (stage != Stage.AWAIT_PAIRED || c == null) return violation(ws)
            val t = SessionCrypto.deriveToken(c.secret, deviceId)
            token = t
            listener.onPaired(m.agentId, t) // before hello: the app persists the token first
            sendHello(ws)
        }

        private fun onChallenge(ws: WebSocket, m: Challenge) {
            val t = token
            val nc = nonceC
            val nonceS = B64.decode(m.nonceS)
            if (stage != Stage.AWAIT_CHALLENGE || t == null || nc == null ||
                nonceS == null || nonceS.size != NONCE_LEN
            ) {
                return violation(ws)
            }
            val (ck, sk) = SessionCrypto.sessionKeys(t, nc, nonceS)
            s2c = FrameCipher(sk)
            synchronized(sendLock) { c2s = FrameCipher(ck) }
            stage = Stage.AWAIT_WELCOME
            ws.send(Protocol.encode(Auth(B64.encode(SessionCrypto.authMac(t, nc, nonceS)))))
        }

        override fun onMessage(webSocket: WebSocket, bytes: ByteString) {
            if (stage == Stage.CLOSED) return
            val cipher = s2c
            if (cipher == null || (stage != Stage.AWAIT_WELCOME && stage != Stage.READY)) {
                return violation(webSocket)
            }
            val plain = cipher.open(bytes.toByteArray()) ?: return violation(webSocket)
            if (stage == Stage.READY && plain.isNotEmpty() && plain[0] == Protocol.DATA_FRAME) {
                return listener.onData(plain)
            }
            val msg = Protocol.decodeServer(String(plain, Charsets.UTF_8))
            if (stage == Stage.AWAIT_WELCOME) {
                // The first encrypted frame must be the welcome.
                if (msg !is Welcome) return violation(webSocket)
                stage = Stage.READY
                ready = true
                listener.onWelcome(msg)
                return
            }
            when (msg) {
                is Layout -> listener.onLayout(msg)
                is Pong -> listener.onLatency(clock() - msg.t)
                is ErrorMsg -> listener.onServerError(msg.code, msg.message)
                is Slides -> listener.onSlides(msg)
                is Stats -> listener.onStats(msg)
                is StatsHistory -> listener.onStatsHistory(msg)
                is Weather -> listener.onWeather(msg)
                is WeatherClear -> listener.onWeatherClear()
                is Agenda -> listener.onAgenda(msg)
                is Alerts -> listener.onAlerts(msg)
                is Icon -> listener.onIcon(msg)
                is State -> listener.onState(msg)
                is Panel -> listener.onPanel(msg)
                is Procs -> listener.onProcs(msg)
                is Media -> listener.onMedia(msg)
                is SpeakerStart -> listener.onSpeakerStart()
                is Plugins -> listener.onPlugins(msg)
                is PluginMessage -> listener.onPluginMessage(msg)
                is SpeakerFormat -> listener.onSpeaker(msg)
                is SpeakerStop -> listener.onSpeakerStop()
                else -> Unit
            }
        }

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
            // The peer's code may be reserved (1005 when it sent no status); always reply 1000.
            ready = false
            reportClosed(reason.ifEmpty { "closed by agent ($code)" })
            webSocket.close(1000, null)
        }

        override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
            reportClosed(reason.ifEmpty { "closed by agent ($code)" })
        }

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
            reportClosed(if (response?.code == 404) NO_ENDPOINT else t.message ?: "connection failed")
        }
    }

    companion object {
        /** [Listener.onClosed] reason: the agent is too old to know this address. */
        const val NO_ENDPOINT = "no such endpoint"

        private const val NONCE_LEN = 16
        private val REJECTIONS = setOf("pairingFailed", "unknownDevice", "authFailed", "unsupportedProtocol")
    }
}
