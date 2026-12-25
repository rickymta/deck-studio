package io.github.rickymta.deckstudio.net

import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import io.github.rickymta.deckstudio.AgentAddress
import io.github.rickymta.deckstudio.BuildConfig
import io.github.rickymta.deckstudio.DeviceIdentity
import io.github.rickymta.deckstudio.pairing.AgentSession
import io.github.rickymta.deckstudio.pairing.PrefsAgentStore
import io.github.rickymta.deckstudio.protocol.Layout
import io.github.rickymta.deckstudio.protocol.Screen
import io.github.rickymta.deckstudio.protocol.SpeakerFormat
import io.github.rickymta.deckstudio.protocol.Welcome
import java.util.concurrent.TimeUnit
import okhttp3.OkHttpClient

/**
 * A connection of its own to [path] of the agent, apart from the deck's `/ws` so that it lives on
 * without the deck on screen. It is kept up from [start] to [stop] as [LinkLogic] says. Main thread
 * only, except [onData] and what says so.
 */
abstract class SideLink<P : Any>(
    private val context: Context,
    private val path: String,
    private val problems: Problems<P>,
    giveUpMs: Long,
    client: OkHttpClient.Builder = OkHttpClient.Builder(),
) {
    /** The ways it turns itself off that every such connection has. */
    class Problems<P>(val notPaired: P, val outdated: P, val unavailable: P, val gaveUp: P)

    private val client = client
        .pingInterval(0, TimeUnit.SECONDS)
        .connectTimeout(5, TimeUnit.SECONDS)
        .build()
    private val handler = Handler(Looper.getMainLooper())
    private val store = PrefsAgentStore(context.getSharedPreferences(PrefsAgentStore.FILE, Context.MODE_PRIVATE))
    private val session = AgentSession(store, null)

    /** The current connection; any thread may send on it. */
    @Volatile protected var conn: DeckConnection? = null
        private set

    /** Bumped for every connection; callbacks of an older one are dropped. */
    @Volatile private var generation = 0

    /** When the agent was last heard (elapsedRealtime). */
    @Volatile private var lastHeard = 0L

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

    private val logic = LinkLogic(
        ReconnectPolicy(),
        scheduler,
        AgentFinder(context),
        agent = { store.load()?.let { it.agentId to (it.host to it.port) } },
        candidate = session::offerCandidate,
        clock = SystemClock::elapsedRealtime,
        dial = ::dial,
        hangUp = ::hangUp,
        gaveUp = problems.gaveUp,
        giveUpMs = giveUpMs,
        onStatus = { state, problem -> onStatus(state, problem) },
    )

    val state: LinkState get() = logic.state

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

    fun start() = logic.start()

    /** Off for good, by the user or because of [problem]. */
    fun stop(problem: P? = null) = logic.stop(problem)

    protected abstract fun onStatus(state: LinkState, problem: P?)

    /** The connection is gone, whether or not another one follows: give back what belonged to it. */
    protected abstract fun onDropped()

    protected open fun onSpeaker(m: SpeakerFormat) = Unit
    protected open fun onSpeakerStop() = Unit

    /** A message that is not JSON, of the current connection. On the connection's own thread. */
    protected abstract fun onData(message: ByteArray)

    /** Runs [action] on the main thread, unless the current connection has ended by then. Any thread. */
    protected fun onMain(action: () -> Unit) = onMain(generation, action)

    private fun onMain(gen: Int, action: () -> Unit) {
        handler.post { if (gen == generation) action() }
    }

    /** What the agent said is enough to run the stream. */
    protected fun streaming() {
        handler.removeCallbacks(connectTimeout)
        logic.onStreaming()
    }

    private inner class ConnListener(private val gen: Int) : DeckConnection.Listener {
        private fun onMain(action: () -> Unit) = onMain(gen, action)

        private fun heard() {
            lastHeard = SystemClock.elapsedRealtime()
        }

        override fun onWelcome(m: Welcome) = onMain {
            if (session.onWelcome(m.agentId, m.agentName) == AgentSession.WelcomeResult.WrongAgent) {
                return@onMain logic.stop(problems.notPaired)
            }
            heard()
            handler.removeCallbacks(pinger)
            handler.post(pinger)
        }

        override fun onSpeaker(m: SpeakerFormat) = onMain { this@SideLink.onSpeaker(m) }

        override fun onSpeakerStop() = onMain { this@SideLink.onSpeakerStop() }

        override fun onData(message: ByteArray) {
            if (gen != generation) return
            heard()
            this@SideLink.onData(message)
        }

        override fun onLatency(ms: Long) = heard()

        override fun onServerError(code: String, message: String) = onMain {
            if (code == "unavailable") logic.stop(problems.unavailable)
        }

        override fun onAuthRejected(code: String) = onMain {
            logic.stop(if (code == "unsupportedProtocol") problems.outdated else problems.notPaired)
        }

        override fun onClosed(reason: String) = onMain {
            if (reason == DeckConnection.NO_ENDPOINT) return@onMain logic.stop(problems.outdated)
            drop()
            logic.onClosed()
        }

        override fun onPaired(agentId: String, token: ByteArray) = Unit // never pairs
        override fun onLayout(m: Layout) = Unit
    }

    private fun dial() {
        hangUp()
        val gen = generation
        // Read again every time: the deck may have learned a new address or paired again.
        val (host, port) = session.address() ?: return notPaired()
        val credentials = session.credentials(Build.MODEL) ?: return notPaired()
        val dm = context.resources.displayMetrics
        try {
            conn = DeckConnection(
                client,
                AgentAddress.wsUrl(host, port, path),
                DeviceIdentity.deviceId(context),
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

    /** Posted: [LinkLogic] is in the middle of dialing. */
    private fun notPaired() {
        handler.post { logic.stop(problems.notPaired) }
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
        onDropped()
    }

    private companion object {
        const val PING_MS = 2000L

        /** Without a pong or data for this long the connection is dead. */
        const val SILENCE_MS = 6000L

        /** From dialing to [streaming], at most. */
        const val CONNECT_MS = 15_000L
    }
}
