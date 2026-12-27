package io.github.rickymta.deckstudio

import android.annotation.SuppressLint
import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.os.BatteryManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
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
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import io.github.rickymta.deckstudio.alerts.BatteryMonitor
import io.github.rickymta.deckstudio.alerts.BatteryWatch
import io.github.rickymta.deckstudio.alerts.Notifier
import io.github.rickymta.deckstudio.alerts.ReminderStore
import io.github.rickymta.deckstudio.alerts.Reminders
import io.github.rickymta.deckstudio.capture.CaptureControl
import io.github.rickymta.deckstudio.hub.BubbleHub
import io.github.rickymta.deckstudio.microphone.Microphone
import io.github.rickymta.deckstudio.net.AgentFinder
import io.github.rickymta.deckstudio.net.Credentials
import io.github.rickymta.deckstudio.net.DeckConnection
import io.github.rickymta.deckstudio.net.ReconnectLoop
import io.github.rickymta.deckstudio.net.ReconnectPolicy
import io.github.rickymta.deckstudio.net.Scheduler
import io.github.rickymta.deckstudio.pairing.AgentSession
import io.github.rickymta.deckstudio.pairing.AgentStore
import io.github.rickymta.deckstudio.pairing.PairingUri
import io.github.rickymta.deckstudio.pairing.PrefsAgentStore
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.PanelModel
import io.github.rickymta.deckstudio.panel.PanelPageView
import io.github.rickymta.deckstudio.panel.Subscriptions
import io.github.rickymta.deckstudio.panel.WidgetFactory
import io.github.rickymta.deckstudio.plugins.PluginData
import io.github.rickymta.deckstudio.plugins.RunningPlugins
import io.github.rickymta.deckstudio.protocol.Agenda
import io.github.rickymta.deckstudio.protocol.Alerts
import io.github.rickymta.deckstudio.protocol.Icon
import io.github.rickymta.deckstudio.protocol.Layout
import io.github.rickymta.deckstudio.protocol.Media
import io.github.rickymta.deckstudio.protocol.Panel
import io.github.rickymta.deckstudio.protocol.PanelPage
import io.github.rickymta.deckstudio.protocol.PluginMessage
import io.github.rickymta.deckstudio.protocol.Plugins
import io.github.rickymta.deckstudio.protocol.Procs
import io.github.rickymta.deckstudio.protocol.Screen
import io.github.rickymta.deckstudio.protocol.State
import io.github.rickymta.deckstudio.protocol.Stats
import io.github.rickymta.deckstudio.protocol.StatsHistory
import io.github.rickymta.deckstudio.protocol.Weather
import io.github.rickymta.deckstudio.protocol.Welcome
import io.github.rickymta.deckstudio.slides.DashTheme
import io.github.rickymta.deckstudio.slides.SlidePager
import io.github.rickymta.deckstudio.slides.StatsBuffer
import io.github.rickymta.deckstudio.speaker.Speaker
import io.github.rickymta.deckstudio.ui.IconCache
import io.github.rickymta.deckstudio.webcam.Webcam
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

    /** Face icons; outlives reconnects (only [IconCache.deactivate]d when a connection ends). */
    private val icons: IconCache<Bitmap> by lazy {
        IconCache.forApp(applicationContext, ICON_CAP_PX) { hash -> conn?.iconGet(hash) }
            .also {
                // Any thread; the list of grids and the data belong to the main one.
                it.onLoaded = { _ ->
                    runOnUiThread {
                        factory.deckViews.forEach(View::invalidate)
                        data.changed(PanelData.Kind.MEDIA) // it may be the cover
                    }
                }
            }
    }
    private lateinit var pager: SlidePager

    /** What the widgets show. Main thread. */
    private val data = PanelData()
    private val factory: WidgetFactory by lazy { WidgetFactory(data, actions, icons) }

    /** The pages in the pager and their views, by page id. */
    private var pages: List<PanelPage> = emptyList()
    private var pageViews: Map<String, PanelPageView> = emptyMap()

    /** What the agent currently streams to us (our last subscribe). Main thread. */
    private var subscribed = Subscriptions.NONE

    /** The deck page last asked for on this connection; a session starts on the home page (""). */
    private var deckPage = ""
    private lateinit var latency: TextView

    /** Sound, volume, camera and microphone, above every page; says what of them is on. */
    private lateinit var hub: BubbleHub
    private lateinit var overlay: View
    private lateinit var overlayText: TextView
    private lateinit var actionBtn: Button
    private lateinit var changeBtn: Button
    private lateinit var session: AgentSession
    private var conn: DeckConnection? = null
    private var destroyed = false
    private var stopSpeakerListening: (() -> Unit)? = null
    private var stopWebcamListening: (() -> Unit)? = null
    private var stopMicrophoneListening: (() -> Unit)? = null
    private var paused = true

    /** Bumped by every connect(); callbacks of an older connection compare against it and drop. */
    @Volatile private var generation = 0

    /** Rejected / pairing broken / unusable address: no retry of any kind until the user acts. */
    @Volatile private var terminal = false

    /** True from connect() until the current connection reports onClosed. */
    private var live = false
    private var welcomed = false

    private lateinit var batteryMonitor: BatteryMonitor
    private val batteryReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = onBatteryIntent(intent)
    }

    /** An `alerts` message arrived on the current connection. */
    private var alertsThisConnection = false

    /** What runs on the computer; kept over a lost connection until the next one tells. */
    private var plugins = RunningPlugins()

    /** Camera and microphone, if asked for while another app or a dialog was in front. */
    private val whenResumed = LinkedHashSet<CaptureControl<*>>()

    /** A permission dialog of [turnOn] is open; Android refuses a second one. */
    private var asking = false
    private val noPlugins = Runnable { showPlugins(RunningPlugins()) }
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

    /** Fires on every full second while resumed: clocks, countdowns, the playing position. */
    private val clockTick = object : Runnable {
        override fun run() {
            data.changed(PanelData.Kind.CLOCK)
            handler.postDelayed(this, CLOCK_MS - System.currentTimeMillis() % CLOCK_MS)
        }
    }

    /** What widgets ask of the agent. */
    private val actions = object : WidgetFactory.Actions {
        override fun todoSet(id: String, done: Boolean): Boolean {
            // When nobody receives it, its reminder must stay.
            if (!welcomed || conn?.todoSet(id, done) != true) return false
            Reminders.onTodoTick(this@DeckActivity, id, done)
            return true
        }

        override fun mediaCmd(cmd: String) {
            conn?.mediaCmd(cmd)
        }

        override fun toggleSpeaker() {
            Speaker.toggle(this@DeckActivity)
            // Its notification carries the Stop button. Android itself stops asking after two refusals.
            Reminders.requestPermission(this@DeckActivity)
        }

        override fun press(id: String, page: String?) {
            conn?.press(id, page)
        }

        override fun release(id: String, page: String?) {
            conn?.release(id, page)
        }

        override fun cancel(id: String, page: String?) {
            conn?.cancel(id, page)
        }

        override fun setLevel(id: String, page: String?, v: Int) {
            conn?.setLevel(id, page, v)
        }
    }

    private val hubActions = object : BubbleHub.Actions {
        override fun toggleSound() = actions.toggleSpeaker()
        override fun startCamera() = turnOn(Webcam)
        override fun stopCamera() = Webcam.stop()
        override fun flipCamera() = Webcam.flip()
        override fun startMicrophone() = turnOn(Microphone)
        override fun stopMicrophone() = Microphone.stop()

        override fun disconnect() {
            // They have their own connections and would go on without this screen.
            // Now, not in onDestroy: until then the computer could turn one on again.
            generation++
            conn?.close()
            stopSideLinks()
            finish() // the screen below only connects on a tap
        }

        override fun onOpenChanged(open: Boolean) {
            if (Build.VERSION.SDK_INT < 33) return
            val callback = closeHub as OnBackInvokedCallback
            if (open) {
                onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, callback)
            } else {
                onBackInvokedDispatcher.unregisterOnBackInvokedCallback(callback)
            }
        }
    }

    /** An OnBackInvokedCallback, which older Androids do not have. */
    private val closeHub: Any? = if (Build.VERSION.SDK_INT >= 33) OnBackInvokedCallback { hub.close() } else null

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
                // These are still with the computer it was paired with; they are one tap away again.
                runOnUiThread { stopSideLinks() }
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
            runOnUiThread { if (current()) onWelcomeUi(m.agentName) }
        }

        override fun onIcon(m: Icon) {
            if (current()) icons.putBase64(m.hash, m.png)
        }

        override fun onLayout(m: Layout) = runOnUiThread { if (current()) factory.decks.setLayout(m) }

        override fun onState(m: State) = runOnUiThread { if (current()) factory.decks.applyState(m) }

        override fun onLatency(ms: Long) = runOnUiThread {
            if (current()) {
                latency.text = getString(R.string.latency_ms, ms)
                data.latencyMs = ms
                data.changed(PanelData.Kind.STATUS)
            }
        }

        override fun onServerError(code: String, message: String) = runOnUiThread {
            if (current()) latency.text = getString(R.string.server_error, code, message)
        }

        override fun onPanel(m: Panel) = runOnUiThread {
            if (current()) showPages(PanelModel.sanitize(m.pages))
        }

        override fun onStatsHistory(m: StatsHistory) = runOnUiThread {
            if (current()) {
                if (m.intervalMs > 0) data.buffer.intervalMs = m.intervalMs
                data.buffer.seed(m.points)
                data.changed(PanelData.Kind.STATS)
            }
        }

        override fun onStats(m: Stats) = runOnUiThread {
            if (current()) {
                data.stats = m
                data.buffer.addSampled(StatsBuffer.pointOf(m))
                data.changed(PanelData.Kind.STATS)
            }
        }

        override fun onProcs(m: Procs) = runOnUiThread {
            if (current()) {
                data.procs = m
                data.changed(PanelData.Kind.PROCS)
            }
        }

        override fun onMedia(m: Media) = runOnUiThread {
            if (current()) {
                data.media = m
                data.mediaReceivedAt = SystemClock.elapsedRealtime()
                data.changed(PanelData.Kind.MEDIA)
            }
        }

        override fun onWeather(m: Weather) = runOnUiThread { if (current()) showWeather(m) }

        override fun onWeatherClear() = runOnUiThread { if (current()) showWeather(null) }

        override fun onAgenda(m: Agenda) = runOnUiThread {
            if (!current()) return@runOnUiThread
            data.todos = m.todos
            data.changed(PanelData.Kind.TODOS)
            store.load()?.let { Reminders.onAgenda(this@DeckActivity, it.agentId, m.todos) }
            // Fallback for agents that never send `alerts`: wait briefly for them, then use defaults.
            if (!alertsThisConnection && !ReminderStore.of(this@DeckActivity).hasAlerts()) {
                handler.removeCallbacks(askWithDefaults)
                handler.postDelayed(askWithDefaults, ALERTS_WAIT_MS)
            }
        }

        override fun onSpeakerStart() = runOnUiThread {
            if (!current()) return@runOnUiThread
            Speaker.start(this@DeckActivity)
            if (!paused) Reminders.requestPermission(this@DeckActivity)
        }

        override fun onPlugins(m: Plugins) = runOnUiThread {
            if (!current()) return@runOnUiThread
            handler.removeCallbacks(noPlugins)
            showPlugins(RunningPlugins(m.ids.toSet()))
        }

        override fun onPluginMessage(m: PluginMessage) = runOnUiThread {
            if (!current() || !PluginData.isStart(m.data)) return@runOnUiThread
            when (m.plugin) {
                RunningPlugins.WEBCAM -> turnOn(Webcam)
                RunningPlugins.MICROPHONE -> turnOn(Microphone)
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
        stopSpeakerListening = Speaker.listen {
            data.speaker = it
            data.changed(PanelData.Kind.SPEAKER)
            if (::hub.isInitialized) hub.show(it)
        }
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
        handler.removeCallbacks(clockTick)
        handler.post(clockTick)
        val waiting = whenResumed.toList()
        whenResumed.clear()
        waiting.forEach(::turnOn)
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
        handler.removeCallbacks(clockTick)
        syncSubscription() // streams off while backgrounded
        hub.close()
        loop.cancel()
        handler.removeCallbacks(pinger)
        // Cheap stuck-key guard: a finger can be lifted while we are backgrounded.
        factory.decks.cancelAll()
        super.onPause()
    }

    override fun onStop() {
        super.onStop()
        if (isChangingConfigurations) return
        Webcam.onHidden(this)
        Microphone.onHidden(this)
    }

    private fun stopSideLinks() {
        Speaker.stop()
        Webcam.stop()
        Microphone.stop()
    }

    /** Now, or as soon as this is in front and no permission dialog is open. */
    private fun turnOn(control: CaptureControl<*>) {
        if (paused || asking) whenResumed += control else asking = control.request(this)
    }

    override fun onRequestPermissionsResult(code: Int, permissions: Array<out String>, results: IntArray) {
        super.onRequestPermissionsResult(code, permissions, results)
        val control = listOf(Webcam, Microphone).find { it.requestCode == code } ?: return
        asking = false
        whenResumed -= control // answered: do not ask again right away
        control.onPermissions(this, permissions, results)
    }

    private fun buildUi(restoreSlide: String?) {
        val root = FrameLayout(this)
        root.setBackgroundColor(DashTheme.BG)

        pager = SlidePager(this).apply {
            onSwipeStart = { factory.decks.cancelForSwipe() }
            isHolding = { factory.decks.holdingBlocksSwipe() }
            prefer(restoreSlide)
            onSlideChanged = { id ->
                getSharedPreferences(UI_PREFS, MODE_PRIVATE).edit().putString(KEY_SLIDE, id).apply()
                syncSubscription()
            }
        }
        showPages(PanelModel.defaults, placeholder = true) // until (or unless) the agent sends `panel`
        root.addView(pager, match())

        // Bottom-left, level with the page dots: inside the strip every page reserves for them,
        // so it never covers a widget. Capped at the left half (minus the dots' half-width) so a
        // long server error cannot run under the dots.
        latency = TextView(this).apply {
            setTextColor(DashTheme.MUTED)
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
            setBackgroundColor(OVERLAY_BG)
            isClickable = true
            visibility = View.GONE
        }
        overlayText = TextView(this).apply {
            setTextColor(DashTheme.TEXT)
            textSize = 22f
            typeface = Typeface.DEFAULT_BOLD
            gravity = Gravity.CENTER
        }
        box.addView(overlayText, wrap())
        val buttons = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL }
        actionBtn = overlayButton()
        buttons.addView(actionBtn, buttonParams())
        changeBtn = overlayButton().apply {
            setText(R.string.change_address)
            setOnClickListener { finish() }
        }
        buttons.addView(changeBtn, buttonParams())
        box.addView(buttons, wrap())
        overlay = box
        root.addView(box, match())
        // Last, so it also works while the overlay covers the pages: the sound has its own connection.
        hub = BubbleHub(this, hubActions)
        root.addView(hub.scrim, match())
        root.addView(hub, FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        hub.show(data.speaker)
        stopWebcamListening = Webcam.listen { hub.show(it) }
        stopMicrophoneListening = Microphone.listen { hub.show(it) }
        root.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> hub.float.settle() }
        setContentView(root)
    }

    /** Puts [next] in the pager; the views are rebuilt only when the pages really changed. */
    private fun showPages(next: List<PanelPage>, placeholder: Boolean = false) {
        if (next != pages) {
            factory.decks.retire() // before their views go away: a held key must not stay down
            pages = next
            pageViews = next.associate { it.id to PanelPageView(this, it, factory) }
        }
        pager.setSlides(next.map { it.id }, placeholder, pageViews::getValue)
        syncSubscription()
    }

    /** Hides what belongs to a plugin that does not run on the computer. */
    private fun showPlugins(next: RunningPlugins) {
        if (next == plugins) return
        plugins = next
        data.speakerAvailable = next.phoneAudio
        data.changed(PanelData.Kind.SPEAKER)
        hub.show(next)
    }

    private fun showWeather(m: Weather?) {
        data.weather = m
        data.changed(PanelData.Kind.WEATHER)
    }

    /** Asks for what the visible page needs, only when that differs from what was asked last. */
    private fun syncSubscription() {
        val c = conn ?: return
        if (!welcomed) return
        val page = pages.firstOrNull { it.id == pager.current() }
        val want = Subscriptions.want(page, paused)
        if (want != subscribed) {
            subscribed = want
            c.subscribe(want.stats, want.procs)
        }
        val root = Subscriptions.deckPage(page)
        if (root != null && root != deckPage) {
            deckPage = root
            c.deckPage(root.ifEmpty { null })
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
        subscribed = Subscriptions.NONE
        pairSaved = false
        whenResumed.clear()
        data.clear() // the previous session's numbers must not flash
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
        data.battery = pct to charging
        data.changed(PanelData.Kind.STATUS)
        batteryMonitor.onReading(pct, charging)
    }

    private fun onWelcomeUi(agentName: String) {
        welcomed = true
        data.agentName = agentName
        data.changed(PanelData.Kind.STATUS)
        batteryMonitor.onWelcomed()
        alertsThisConnection = false
        handler.removeCallbacks(noPlugins)
        handler.postDelayed(noPlugins, PLUGINS_WAIT_MS) // it may be too old to tell
        icons.activate() // the encrypted session is up: icon requests may go out
        subscribed = Subscriptions.NONE // a fresh session starts unsubscribed
        deckPage = "" // and on the home page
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
        subscribed = Subscriptions.NONE
        conn = null
        icons.deactivate()
        handler.removeCallbacks(pinger)
        factory.decks.cancelAll()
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
                showPlugins(RunningPlugins())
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
        factory.decks.cancelAll()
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

    /** Back up to Android 15; later ones only call what [hubActions] registers. */
    @SuppressLint("GestureBackNavigation")
    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        @Suppress("DEPRECATION")
        if (hub.isOpen) hub.close() else super.onBackPressed()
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
        factory.decks.cancelAll()
        unregisterReceiver(batteryReceiver)
        stopSpeakerListening?.invoke()
        stopWebcamListening?.invoke()
        stopMicrophoneListening?.invoke()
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

    private fun buttonParams() = wrap().apply { setMargins(dp(6), dp(16), dp(6), 0) }

    /** Overlay button on a card: the shared fill and border, a ripple while pressed. */
    private fun overlayButton() = Button(this).apply {
        val card = GradientDrawable().apply {
            setColor(DashTheme.CARD)
            setStroke(dp(1).coerceAtLeast(1), DashTheme.LINE)
            cornerRadius = dp(12).toFloat()
        }
        background = RippleDrawable(ColorStateList.valueOf(DashTheme.LINE), card, null)
        stateListAnimator = null // flat: no elevation shadow
        setTextColor(DashTheme.TEXT)
        setPadding(dp(20), dp(10), dp(20), dp(10))
    }

    companion object {
        const val EXTRA_PAIRING = "pairing"
        private const val CLOCK_MS = 1000L
        private const val OVERLAY_BG = 0xE607080C.toInt() // DashTheme.BG at 90 %
        private const val PING_MS = 2000L
        private const val ALERTS_WAIT_MS = 2000L
        private const val PLUGINS_WAIT_MS = 2000L
        private const val ICON_CAP_PX = 256
        private const val UI_PREFS = "deckstudio_ui"
        private const val KEY_SLIDE = "slide"
        private const val STATE_SLIDE = "slide"
    }
}
