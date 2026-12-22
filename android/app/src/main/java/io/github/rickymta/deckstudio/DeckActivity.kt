package io.github.rickymta.deckstudio

import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.BatteryManager
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Typeface
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.text.TextUtils
import android.util.DisplayMetrics
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import io.github.rickymta.deckstudio.alerts.BatteryMonitor
import io.github.rickymta.deckstudio.alerts.BatteryWatch
import io.github.rickymta.deckstudio.alerts.Notifier
import io.github.rickymta.deckstudio.alerts.ReminderStore
import io.github.rickymta.deckstudio.alerts.Reminders
import io.github.rickymta.deckstudio.net.AgentFinder
import io.github.rickymta.deckstudio.net.Credentials
import io.github.rickymta.deckstudio.net.DeckConnection
import io.github.rickymta.deckstudio.net.ReconnectLoop
import io.github.rickymta.deckstudio.net.ReconnectPolicy
import io.github.rickymta.deckstudio.net.Scheduler
import io.github.rickymta.deckstudio.pairing.AgentStore
import io.github.rickymta.deckstudio.pairing.AgentSession
import io.github.rickymta.deckstudio.pairing.PairingUri
import io.github.rickymta.deckstudio.pairing.PrefsAgentStore
import io.github.rickymta.deckstudio.protocol.Agenda
import io.github.rickymta.deckstudio.protocol.Alerts
import io.github.rickymta.deckstudio.protocol.Icon
import io.github.rickymta.deckstudio.protocol.Layout
import io.github.rickymta.deckstudio.protocol.Screen
import io.github.rickymta.deckstudio.protocol.Slides
import io.github.rickymta.deckstudio.protocol.State
import io.github.rickymta.deckstudio.protocol.Stats
import io.github.rickymta.deckstudio.protocol.StatsHistory
import io.github.rickymta.deckstudio.protocol.Weather
import io.github.rickymta.deckstudio.protocol.Welcome
import io.github.rickymta.deckstudio.slides.AgendaSlide
import io.github.rickymta.deckstudio.slides.DetailsSlide
import io.github.rickymta.deckstudio.slides.SlidePager
import io.github.rickymta.deckstudio.slides.StatsBuffer
import io.github.rickymta.deckstudio.ui.DeckGridView
import io.github.rickymta.deckstudio.ui.IconCache
import java.util.concurrent.TimeUnit
import okhttp3.OkHttpClient

class DeckActivity : Activity() {
    private val client = OkHttpClient.Builder()
        .pingInterval(0, TimeUnit.SECONDS)
        .connectTimeout(5, TimeUnit.SECONDS) // a dead IP must not stall each retry for the 10 s default
        .build()
    private val handler = Handler(Looper.getMainLooper())
    private val policy = ReconnectPolicy()
    private lateinit var finder: AgentFinder
    private lateinit var loop: ReconnectLoop
    private lateinit var store: AgentStore
    private lateinit var grid: DeckGridView

    /** Face icons; outlives reconnects (only [IconCache.deactivate]d when a connection ends). */
    private val icons: IconCache<Bitmap> by lazy {
        IconCache.forApp(applicationContext, ICON_CAP_PX) { hash -> conn?.iconGet(hash) }
            .also { it.onLoaded = { _ -> grid.postInvalidate() } }
    }
    private lateinit var pager: SlidePager
    private lateinit var details: DetailsSlide
    private lateinit var agenda: AgendaSlide
    private val statsBuffer = StatsBuffer()
    private var lastStats: Stats? = null

    /** Whether the agent currently streams `stats` to us (our last subscribe). Main thread. */
    private var subscribed = false
    private lateinit var latency: TextView
    private lateinit var overlay: View
    private lateinit var overlayText: TextView
    private lateinit var actionBtn: Button
    private lateinit var changeBtn: Button
    private lateinit var session: AgentSession
    private var conn: DeckConnection? = null
    private var destroyed = false
    private var paused = true

    /** Bumped by every connect(); callbacks of an older connection compare against it and drop. */
    @Volatile private var generation = 0

    /** Rejected / pairing broken / unusable address: no retry of any kind until the user acts. */
    @Volatile private var terminal = false

    /** True from connect() until the current connection reports onClosed. */
    private var live = false
    private var welcomed = false

    private lateinit var batteryMonitor: BatteryMonitor
    private var lastBattery: Pair<Int, Boolean>? = null
    private val batteryReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = onBatteryIntent(intent)
    }

    /** An `alerts` message arrived on the current connection. */
    private var alertsThisConnection = false
    private val askWithDefaults = Runnable {
        if (!destroyed) Reminders.maybeRequestPermission(this, Alerts())
    }

    /** The current connection sends `pair` with a QR secret; [pairSaved] once `paired` was stored. */
    @Volatile private var pairingAttempt = false
    @Volatile private var pairSaved = false

    private val pinger = object : Runnable {
        override fun run() {
            conn?.ping()
            icons.pump() // expire lost icon requests, send queued ones
            handler.postDelayed(this, PING_MS)
        }
    }
    private val scheduler = object : Scheduler {
        private var pendingAction: Runnable? = null
        override fun post(delayMs: Long, action: Runnable) {
            cancel()
            pendingAction = action
            handler.postDelayed(action, delayMs)
        }
        override fun cancel() {
            pendingAction?.let { handler.removeCallbacks(it) }
            pendingAction = null
        }
    }

    /** Forwards one connection's callbacks, dropping them once a newer connection exists. */
    private inner class ConnListener(private val gen: Int) : DeckConnection.Listener {
        private fun current() = gen == generation && !destroyed

        override fun onPaired(agentId: String, token: ByteArray) {
            if (!current()) return
            if (session.onPaired(agentId, token) == AgentSession.PairResult.WrongAgent) {
                terminal = true // before close(): the onClosed that follows must not schedule a retry
                conn?.close()
                runOnUiThread { if (current()) showTerminal(getString(R.string.wrong_computer), Action.ScanAgain) }
            } else {
                pairSaved = true
                // Pairing with a different agent: its reminders must not keep firing meanwhile.
                val reminders = ReminderStore.of(this@DeckActivity)
                if (reminders.agentId() != agentId) Reminders.forget(this@DeckActivity)
            }
        }

        override fun onAuthRejected(code: String) {
            if (!current()) return
            terminal = true
            runOnUiThread { if (current()) showRejected(code) }
        }

        override fun onWelcome(m: Welcome) {
            if (!current()) return
            if (session.onWelcome(m.agentId, m.agentName) == AgentSession.WelcomeResult.WrongAgent) {
                terminal = true
                conn?.close()
                runOnUiThread { if (current()) showTerminal(getString(R.string.agent_changed), Action.PairAgain) }
                return
            }
            runOnUiThread { if (current()) onWelcomeUi() }
        }

        override fun onIcon(m: Icon) {
            if (current()) icons.putBase64(m.hash, m.png)
        }

        override fun onLayout(m: Layout) = runOnUiThread { if (current()) grid.setLayout(m) }

        override fun onState(m: State) = runOnUiThread { if (current()) grid.applyState(m) }

        override fun onLatency(ms: Long) = runOnUiThread {
            if (current()) latency.text = getString(R.string.latency_ms, ms)
        }

        override fun onServerError(code: String, message: String) = runOnUiThread {
            if (current()) latency.text = getString(R.string.server_error, code, message)
        }

        override fun onSlides(m: Slides) = runOnUiThread { if (current()) applySlides(m.order) }

        override fun onStatsHistory(m: StatsHistory) = runOnUiThread {
            if (current()) {
                if (m.intervalMs > 0) statsBuffer.intervalMs = m.intervalMs
                statsBuffer.seed(m.points)
                refreshSlide()
            }
        }

        override fun onStats(m: Stats) = runOnUiThread {
            if (current()) {
                lastStats = m
                statsBuffer.addSampled(StatsBuffer.pointOf(m))
                refreshSlide()
            }
        }

        override fun onWeather(m: Weather) = runOnUiThread { if (current()) agenda.setWeather(m) }

        override fun onWeatherClear() = runOnUiThread { if (current()) agenda.setWeather(null) }

        override fun onAgenda(m: Agenda) = runOnUiThread {
            if (!current()) return@runOnUiThread
            agenda.setAgenda(m)
            store.load()?.let { Reminders.onAgenda(this@DeckActivity, it.agentId, m.todos) }
            // Fallback for agents that never send `alerts`: wait briefly for them, then use defaults.
            if (!alertsThisConnection && !ReminderStore.of(this@DeckActivity).hasAlerts()) {
                handler.removeCallbacks(askWithDefaults)
                handler.postDelayed(askWithDefaults, ALERTS_WAIT_MS)
            }
        }

        override fun onAlerts(m: Alerts) = runOnUiThread {
            if (!current()) return@runOnUiThread
            alertsThisConnection = true
            handler.removeCallbacks(askWithDefaults)
            store.load()?.let { Reminders.onAlerts(this@DeckActivity, it.agentId, m) }
            Reminders.maybeRequestPermission(this@DeckActivity, m)
        }

        override fun onClosed(reason: String) = runOnUiThread { if (current()) handleClosed() }
    }

    private enum class Action { PairAgain, ScanAgain }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        store = PrefsAgentStore(getSharedPreferences(PrefsAgentStore.FILE, MODE_PRIVATE))
        finder = AgentFinder(this)
        batteryMonitor = BatteryMonitor(
            settings = { ReminderStore.of(this).alerts() },
            notify = { title, body -> Notifier.battery(this, title, body) },
            send = { pct, charging -> welcomed && conn?.battery(pct, charging) == true },
            // Persisted, so recreating the activity or the process does not warn again.
            watch = ReminderStore.of(this).batteryWarned().let { (first, second) ->
                BatteryWatch(first, second) { f, s -> ReminderStore.of(this).saveBatteryWarned(f, s) }
            },
        )
        registerReceiver(batteryReceiver, IntentFilter(Intent.ACTION_BATTERY_CHANGED))?.let(::onBatteryIntent)
        loop = ReconnectLoop(
            policy,
            scheduler,
            finder,
            agent = { store.load()?.let { it.agentId to (it.host to it.port) } },
            candidate = { h, p -> session.offerCandidate(h, p) },
            dial = { if (!destroyed && !paused && !terminal) connect() },
            onWaiting = { showOverlay(getString(R.string.reconnecting, it), null, true) },
        )
        // The pairing secret is single-use: only the first creation may use the intent extra.
        // A recreated instance (config change, process death) always has savedInstanceState and
        // must not re-send a secret that was already consumed.
        val pending = if (savedInstanceState == null) {
            intent.getStringExtra(EXTRA_PAIRING)?.let { PairingUri.parse(it) }
        } else {
            null
        }
        session = AgentSession(store, pending)
        buildUi(savedInstanceState?.getString(STATE_SLIDE)
            ?: getSharedPreferences(UI_PREFS, MODE_PRIVATE).getString(KEY_SLIDE, null))
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        pager.remembered()?.let { outState.putString(STATE_SLIDE, it) }
    }

    override fun onResume() {
        super.onResume()
        paused = false
        agenda.setActive(true)
        if (terminal) return
        if (live) {
            if (welcomed) {
                handler.removeCallbacks(pinger)
                handler.post(pinger)
                syncSubscription()
            }
        } else {
            connect()
        }
    }

    override fun onPause() {
        paused = true
        agenda.setActive(false)
        syncSubscription() // stats off while backgrounded
        loop.cancel()
        handler.removeCallbacks(pinger)
        // Cheap stuck-key guard: a finger can be lifted while we are backgrounded.
        grid.cancelAll()
        super.onPause()
    }

    private fun buildUi(restoreSlide: String?) {
        val root = FrameLayout(this)
        root.setBackgroundColor(Color.BLACK)

        grid = DeckGridView(this)
        grid.onButtonPress = { id, page -> conn?.press(id, page) }
        grid.onButtonRelease = { id, page -> conn?.release(id, page) }
        grid.onButtonCancel = { id, page -> conn?.cancel(id, page) }
        grid.onSetLevel = { id, page, v -> conn?.setLevel(id, page, v) }
        grid.icons = icons
        details = DetailsSlide(this).also { d -> lastBattery?.let { d.setBattery(it.first, it.second) } }
        agenda = AgendaSlide(this).apply {
            canToggle = { welcomed && conn != null }
            onToggle = { id, done ->
                conn?.todoSet(id, done)
                Reminders.onTodoTick(this@DeckActivity, id, done)
            }
        }
        pager = SlidePager(this).apply {
            onSwipeStart = { grid.cancelForSwipe() }
            isHolding = { grid.holdingBlocksSwipe() }
            prefer(restoreSlide)
            onSlideChanged = { id ->
                getSharedPreferences(UI_PREFS, MODE_PRIVATE).edit().putString(KEY_SLIDE, id).apply()
                syncSubscription()
                refreshSlide()
            }
            setSlides(listOf(SLIDE_DECK), placeholder = true, viewFor = ::viewFor)
        }
        root.addView(pager, match())

        // Bottom-left, level with the page dots: inside the strip every slide reserves for them,
        // so it never covers a card or the "updated N h ago" warning. Capped at the left half
        // (minus the dots' half-width) so a long server error cannot run under the dots.
        latency = TextView(this).apply {
            setTextColor(0xFF8A93A6.toInt())
            textSize = 11f
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            includeFontPadding = false
            maxWidth = resources.displayMetrics.widthPixels / 2 - dp(40)
        }
        root.addView(
            latency,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM or Gravity.START,
            ).apply {
                leftMargin = dp(14)
                bottomMargin = dp(3)
            },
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
        actionBtn = Button(this)
        buttons.addView(actionBtn, wrap())
        changeBtn = Button(this).apply {
            setText(R.string.change_address)
            setOnClickListener { finish() }
        }
        buttons.addView(changeBtn, wrap())
        box.addView(buttons, wrap())
        overlay = box
        root.addView(box, match())
        setContentView(root)
    }

    private fun viewFor(id: String): View = when (id) {
        SLIDE_DETAILS -> details
        SLIDE_AGENDA -> agenda
        else -> grid
    }

    /** `slides` from the agent; unknown ids (e.g. a retired "overview" from an older agent) are dropped; none known (or none sent) → the deck. */
    private fun applySlides(order: List<String>) {
        val known = order.filter { it == SLIDE_DETAILS || it == SLIDE_DECK || it == SLIDE_AGENDA }.distinct()
        pager.setSlides(known.ifEmpty { listOf(SLIDE_DECK) }, viewFor = ::viewFor)
        syncSubscription()
        refreshSlide()
    }

    private fun wantsStats() = !paused && pager.current() == SLIDE_DETAILS

    /** subscribe(true) only on the `details` slide while resumed; false on leaving it or on pause. */
    private fun syncSubscription() {
        val c = conn ?: return
        if (!welcomed) return
        val want = wantsStats()
        if (want != subscribed) {
            subscribed = want
            c.subscribe(want)
        }
    }

    /** Pushes the newest data into the slide on screen (the hidden one is updated when shown). */
    private fun refreshSlide() {
        val s = lastStats
        if (pager.current() == SLIDE_DETAILS) {
            if (s != null) details.update(s, statsBuffer) else details.setBuffer(statsBuffer)
        }
    }

    @Suppress("DEPRECATION") // getRealMetrics: Display API for API 21 compatibility
    private fun connect() {
        loop.cancel()
        handler.removeCallbacks(pinger)
        val gen = ++generation // invalidates every callback of the connection we are replacing
        conn?.close()
        conn = null
        live = false
        welcomed = false
        subscribed = false
        pairSaved = false
        lastStats = null // the previous session's numbers must not flash
        statsBuffer.clear()
        details.clear()
        agenda.setWeather(null)
        agenda.setAgenda(Agenda(emptyList()))
        refreshSlide()
        latency.text = ""
        if (policy.failures() == 0) overlay.visibility = View.GONE
        val (host, port) = session.address() ?: run {
            showTerminal(getString(R.string.pairing_required), null)
            return
        }
        val dm = DisplayMetrics().also { windowManager.defaultDisplay.getRealMetrics(it) }
        val credentials = session.credentials(Build.MODEL)
        pairingAttempt = credentials is Credentials.Pairing
        if (credentials == null) {
            showTerminal(getString(R.string.pairing_required), null)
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
                ConnListener(gen),
            )
            conn = c
            live = true
            c.connect()
        } catch (e: IllegalArgumentException) {
            showTerminal(getString(R.string.bad_address, e.message.orEmpty()), null)
        }
    }

    private fun onBatteryIntent(intent: Intent) {
        val level = intent.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
        val scale = intent.getIntExtra(BatteryManager.EXTRA_SCALE, -1)
        if (level < 0 || scale <= 0) return
        val status = intent.getIntExtra(BatteryManager.EXTRA_STATUS, -1)
        val charging = intent.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0 ||
            status == BatteryManager.BATTERY_STATUS_CHARGING ||
            status == BatteryManager.BATTERY_STATUS_FULL
        val pct = (level * 100 / scale).coerceIn(0, 100)
        lastBattery = pct to charging
        if (::details.isInitialized) details.setBattery(pct, charging)
        batteryMonitor.onReading(pct, charging)
    }

    private fun onWelcomeUi() {
        welcomed = true
        batteryMonitor.onWelcomed()
        alertsThisConnection = false
        icons.activate() // the encrypted session is up: icon requests may go out
        subscribed = false // a fresh session starts unsubscribed
        syncSubscription()
        policy.onConnected()
        overlay.visibility = View.GONE
        handler.removeCallbacks(pinger)
        if (!paused) handler.post(pinger)
    }

    /** The current connection ended without being rejected. Main thread, current generation only. */
    private fun handleClosed() {
        live = false
        val wasWelcomed = welcomed
        welcomed = false
        subscribed = false
        conn = null
        icons.deactivate()
        handler.removeCallbacks(pinger)
        grid.cancelAll()
        if (terminal) return // rejected / wrong agent: that message stays, nothing is retried
        if (pairingAttempt && !pairSaved) {
            // No token was stored, so a retry would dial the previously saved agent (or none).
            terminal = true
            showTerminal(getString(R.string.pairing_interrupted), Action.ScanAgain)
            return
        }
        if (paused) return // onResume reconnects immediately
        loop.onClosed(wasWelcomed)
    }

    private fun showRejected(code: String) {
        when {
            pairingAttempt -> showTerminal(getString(R.string.pairing_failed, code), Action.ScanAgain)
            code == "unknownDevice" || code == "authFailed" -> {
                // This phone is no longer paired: stop reminders from the old agent's data.
                Reminders.forget(this)
                val name = store.load()?.agentName ?: getString(R.string.unnamed_agent)
                showTerminal(getString(R.string.no_longer_paired, name), Action.PairAgain)
            }
            else -> showTerminal(getString(R.string.auth_rejected, code), null)
        }
    }

    /** Stops every retry path and shows [text]; [action] is the way forward (null: change address). */
    private fun showTerminal(text: String, action: Action?) {
        terminal = true
        loop.cancel()
        conn?.close()
        showOverlay(text, action, action == null)
    }

    private fun showOverlay(text: String, action: Action?, showChange: Boolean) {
        handler.removeCallbacks(pinger)
        grid.cancelAll()
        overlayText.text = text
        when (action) {
            Action.PairAgain -> {
                actionBtn.setText(R.string.pair_again)
                // Keep the stored agent: a successful re-pairing replaces it, and an attacker's
                // "unknownDevice" must not be able to wipe a still-valid token.
                actionBtn.setOnClickListener {
                    Reminders.forget(this)
                    finish()
                }
            }
            Action.ScanAgain -> {
                actionBtn.setText(R.string.scan_again)
                actionBtn.setOnClickListener { finish() }
            }
            null -> Unit
        }
        actionBtn.visibility = if (action == null) View.GONE else View.VISIBLE
        changeBtn.visibility = if (showChange) View.VISIBLE else View.GONE
        overlay.visibility = View.VISIBLE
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
        generation++
        handler.removeCallbacksAndMessages(null)
        loop.cancel()
        grid.cancelAll()
        unregisterReceiver(batteryReceiver)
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
        private const val ALERTS_WAIT_MS = 2000L
        private const val ICON_CAP_PX = 256
        private const val UI_PREFS = "deckstudio_ui"
        private const val KEY_SLIDE = "slide"
        private const val STATE_SLIDE = "slide"
        private const val SLIDE_DETAILS = "details"
        private const val SLIDE_DECK = "deck"
        private const val SLIDE_AGENDA = "agenda"
    }
}
