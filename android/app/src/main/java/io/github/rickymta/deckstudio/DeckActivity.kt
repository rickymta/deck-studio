package io.github.rickymta.deckstudio

import android.app.Activity
import android.graphics.Color
import android.graphics.Typeface
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.DisplayMetrics
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import io.github.rickymta.deckstudio.net.DeckConnection
import io.github.rickymta.deckstudio.net.Credentials
import io.github.rickymta.deckstudio.pairing.AgentSession
import io.github.rickymta.deckstudio.pairing.PairingUri
import io.github.rickymta.deckstudio.pairing.PrefsAgentStore
import io.github.rickymta.deckstudio.protocol.Layout
import io.github.rickymta.deckstudio.protocol.Screen
import io.github.rickymta.deckstudio.protocol.Welcome
import io.github.rickymta.deckstudio.ui.DeckGridView
import java.util.concurrent.TimeUnit
import okhttp3.OkHttpClient

class DeckActivity : Activity(), DeckConnection.Listener {
    private val client = OkHttpClient.Builder().pingInterval(0, TimeUnit.SECONDS).build()
    private val handler = Handler(Looper.getMainLooper())
    private lateinit var grid: DeckGridView
    private lateinit var latency: TextView
    private lateinit var overlay: View
    private lateinit var overlayText: TextView
    private var conn: DeckConnection? = null
    private var destroyed = false
    private lateinit var session: AgentSession

    /** Set when the agent identity check fails; shown instead of the generic "Disconnected". */
    @Volatile private var fatal: String? = null
    private lateinit var reconnectBtn: Button

    /** True while a pairing attempt is in flight / was rejected: Reconnect must not be offered. */
    @Volatile private var pairingAttempt = false

    private val pinger = object : Runnable {
        override fun run() {
            conn?.ping()
            handler.postDelayed(this, PING_MS)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        val store = PrefsAgentStore(getSharedPreferences(PrefsAgentStore.FILE, MODE_PRIVATE))
        // The pairing secret is single-use: only the first creation may use the intent extra.
        // A recreated instance (config change, process death) always has savedInstanceState and
        // must not re-send a secret that was already consumed.
        val pending = if (savedInstanceState == null) {
            intent.getStringExtra(EXTRA_PAIRING)?.let { PairingUri.parse(it) }
        } else {
            null
        }
        session = AgentSession(store, pending)
        buildUi()
        connect()
    }

    private fun buildUi() {
        val root = FrameLayout(this)
        root.setBackgroundColor(Color.BLACK)

        grid = DeckGridView(this)
        grid.onButtonPress = { conn?.press(it) }
        grid.onButtonRelease = { conn?.release(it) }
        root.addView(grid, match())

        latency = TextView(this).apply {
            setTextColor(Color.LTGRAY)
            setBackgroundColor(0x99000000.toInt())
            textSize = 12f
            setPadding(dp(8), dp(4), dp(8), dp(4))
        }
        root.addView(
            latency,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.TOP or Gravity.END,
            ),
        )

        val box = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setBackgroundColor(0xE6000000.toInt())
            isClickable = true
            visibility = View.GONE
        }
        overlayText = TextView(this).apply {
            setTextColor(Color.WHITE)
            textSize = 22f
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
        }
        box.addView(overlayText, wrap())
        val buttons = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        reconnectBtn = Button(this).apply {
            setText(R.string.reconnect)
            setOnClickListener { connect() }
        }
        buttons.addView(reconnectBtn, wrap())
        buttons.addView(
            Button(this).apply {
                setText(R.string.change_address)
                setOnClickListener { finish() }
            },
            wrap(),
        )
        box.addView(buttons, wrap())
        overlay = box
        root.addView(box, match())
        setContentView(root)
    }

    @Suppress("DEPRECATION") // getRealMetrics: Display API for API 21 compatibility
    private fun connect() {
        handler.removeCallbacks(pinger)
        fatal = null
        conn?.close()
        overlay.visibility = View.GONE
        latency.text = ""
        val (host, port) = session.address() ?: run {
            showDisconnected(getString(R.string.pairing_required))
            return
        }
        val dm = DisplayMetrics().also { windowManager.defaultDisplay.getRealMetrics(it) }
        val credentials = session.credentials(Build.MODEL)
        pairingAttempt = credentials is Credentials.Pairing
        reconnectBtn.visibility = View.VISIBLE
        if (credentials == null) {
            showDisconnected(getString(R.string.pairing_required))
            return
        }
        try {
            val c = DeckConnection(
                client,
                AgentAddress.wsUrl(host, port),
                DeviceIdentity.deviceId(this),
                BuildConfig.VERSION_NAME,
                Screen(dm.widthPixels, dm.heightPixels),
                credentials,
                this,
            )
            conn = c
            c.connect()
        } catch (e: IllegalArgumentException) {
            conn = null
            showDisconnected(getString(R.string.bad_address, e.message.orEmpty()))
        }
    }

    // Listener callbacks arrive on OkHttp threads; a superseded connection was closed first and
    // its late onClosed is guarded by `destroyed`.
    override fun onPaired(agentId: String, token: ByteArray) {
        if (session.onPaired(agentId, token) == AgentSession.PairResult.WrongAgent) {
            fatal = getString(R.string.wrong_computer)
            conn?.close()
            runOnUiThread {
                if (destroyed) return@runOnUiThread
                showDisconnected(fatal.orEmpty())
                if (pairingAttempt) reconnectBtn.visibility = View.GONE
            }
        }
    }

    override fun onAuthRejected(code: String) = runOnUiThread {
        if (destroyed) return@runOnUiThread
        showDisconnected(getString(R.string.auth_rejected, code))
        if (pairingAttempt) reconnectBtn.visibility = View.GONE // back to pairing, not a retry
    }

    override fun onWelcome(m: Welcome) {
        if (session.onWelcome(m.agentId, m.agentName) == AgentSession.WelcomeResult.WrongAgent) {
            fatal = getString(R.string.agent_changed)
            conn?.close()
            runOnUiThread { if (!destroyed) showDisconnected(fatal.orEmpty()) }
            return
        }
        runOnUiThread { onWelcomeUi() }
    }

    private fun onWelcomeUi() {
        if (destroyed) return
        handler.removeCallbacks(pinger)
        handler.post(pinger)
    }

    override fun onLayout(m: Layout) = runOnUiThread { if (!destroyed) grid.setLayout(m) }

    override fun onLatency(ms: Long) = runOnUiThread {
        if (!destroyed) latency.text = getString(R.string.latency_ms, ms)
    }

    override fun onServerError(code: String, message: String) = runOnUiThread {
        if (!destroyed) latency.text = getString(R.string.server_error, code, message)
    }

    override fun onClosed(reason: String) = runOnUiThread {
        if (destroyed) return@runOnUiThread
        showDisconnected(fatal ?: getString(R.string.disconnected))
    }

    private fun showDisconnected(text: String) {
        handler.removeCallbacks(pinger)
        grid.cancelAll()
        overlayText.text = text
        overlay.visibility = View.VISIBLE
    }

    override fun onPause() {
        // Cheap stuck-key guard: a finger can be lifted while we are backgrounded.
        grid.cancelAll()
        super.onPause()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) hideSystemUi()
    }

    @Suppress("DEPRECATION")
    private fun hideSystemUi() {
        window.decorView.systemUiVisibility =
            View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY or
                View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or
                View.SYSTEM_UI_FLAG_FULLSCREEN or
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE or
                View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION or
                View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
    }

    override fun onDestroy() {
        destroyed = true
        handler.removeCallbacks(pinger)
        grid.cancelAll()
        conn?.close()
        super.onDestroy()
    }

    private fun dp(v: Int) = (v * resources.displayMetrics.density).toInt()
    private fun match() = FrameLayout.LayoutParams(
        ViewGroup.LayoutParams.MATCH_PARENT,
        ViewGroup.LayoutParams.MATCH_PARENT,
    )
    private fun wrap() = LinearLayout.LayoutParams(
        ViewGroup.LayoutParams.WRAP_CONTENT,
        ViewGroup.LayoutParams.WRAP_CONTENT,
    )

    companion object {
        const val EXTRA_PAIRING = "pairing"
        private const val PING_MS = 2000L
    }
}
