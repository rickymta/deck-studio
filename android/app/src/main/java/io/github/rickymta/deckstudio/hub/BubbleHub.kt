package io.github.rickymta.deckstudio.hub

import android.annotation.SuppressLint
import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.TextUtils
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.SeekBar
import android.widget.TextView
import android.widget.Toast
import io.github.rickymta.deckstudio.R
import io.github.rickymta.deckstudio.microphone.MicrophoneStatus
import io.github.rickymta.deckstudio.net.LinkState
import io.github.rickymta.deckstudio.plugins.RunningPlugins
import io.github.rickymta.deckstudio.slides.DashTheme
import io.github.rickymta.deckstudio.speaker.SpeakerStatus
import io.github.rickymta.deckstudio.ui.BubblePlace
import io.github.rickymta.deckstudio.ui.EdgeFloat
import io.github.rickymta.deckstudio.webcam.WebcamStatus

/**
 * One bubble above every page for the sound, the camera and the microphone, like the chat heads of a
 * messenger. Closed, it shows what is on, and does not fade while the camera or the microphone is.
 * A tap opens it: a round button for each, below them the controls of the chosen one, and at the end
 * the way to leave the computer.
 */
@SuppressLint("ViewConstructor")
class BubbleHub(context: Context, private val actions: Actions) : LinearLayout(context) {
    interface Actions {
        fun toggleSound()
        fun startCamera()
        fun stopCamera()
        fun flipCamera()
        fun startMicrophone()
        fun stopMicrophone()

        /** Turns off everything above and leaves the computer until the user connects again. */
        fun disconnect()

        /** The Back button closes it while it is open. */
        fun onOpenChanged(open: Boolean)
    }

    private val density = resources.displayMetrics.density
    private val prefs = context.getSharedPreferences(EdgeFloat.PREFS, Context.MODE_PRIVATE)
    private val volume = PhoneVolume(context) { showVolume() }

    // "place" is where the bubble of the sound was before there was one for everything.
    val float = EdgeFloat(this, "place", BubblePlace(BubblePlace.Edge.RIGHT, 0.5f))

    /** Behind the open bubble and above everything else: a tap there closes it. */
    val scrim = View(context).apply {
        setBackgroundColor(SCRIM)
        visibility = View.GONE
        contentDescription = "Close"
        setOnClickListener { close() }
    }

    private var state = HubState()
    private var chosen = Tool.SOUND
    private var sound: SpeakerStatus? = null
    private var camera: WebcamStatus? = null
    private var microphone: MicrophoneStatus? = null

    var isOpen = false
        private set
    private val closeLater = Runnable { close() }

    private val head = LinearLayout(context).apply { gravity = Gravity.CENTER }
    private val tabs = LinearLayout(context).apply { gravity = Gravity.CENTER }
    private val tabViews = Tool.entries.associateWith { tool ->
        round(icon(tool)).apply {
            contentDescription = title(tool)
            setOnClickListener {
                choose(tool)
            }
        }
    }

    private val soundText = statusText()
    private val soundButton = button { actions.toggleSound() }
    private val cameraText = statusText()
    private val flip = button { actions.flipCamera() }.apply { text = "Switch camera" }
    private val cameraButton = button { if (Tool.CAMERA in state.on) actions.stopCamera() else actions.startCamera() }
    private val microphoneText = statusText()
    private val microphoneButton =
        button { if (Tool.MICROPHONE in state.on) actions.stopMicrophone() else actions.startMicrophone() }

    private val slider = SeekBar(context).apply {
        max = volume.steps.max
        progressTintList = ColorStateList.valueOf(DashTheme.MEDIA)
        thumbTintList = ColorStateList.valueOf(DashTheme.MEDIA)
        progressBackgroundTintList = ColorStateList.valueOf(DashTheme.MUTED)
        contentDescription = "Phone volume"
        setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(bar: SeekBar, progress: Int, fromUser: Boolean) {
                if (fromUser) volume.index = progress
            }
            override fun onStartTrackingTouch(bar: SeekBar) = Unit
            override fun onStopTrackingTouch(bar: SeekBar) = showVolume()
        })
    }
    private val percent = TextView(context).apply {
        setTextColor(DashTheme.TEXT)
        textSize = 15f
        typeface = Typeface.DEFAULT_BOLD
        gravity = Gravity.END
    }
    private val volumeRow = LinearLayout(context).apply {
        gravity = Gravity.CENTER_VERTICAL
        addView(step("−", "Quieter", -1), LayoutParams(dp(BUTTON_DP), dp(BUTTON_DP)))
        addView(slider, LayoutParams(0, dp(BUTTON_DP), 1f))
        addView(step("+", "Louder", 1), LayoutParams(dp(BUTTON_DP), dp(BUTTON_DP)))
        addView(percent, LayoutParams(dp(52), ViewGroup.LayoutParams.WRAP_CONTENT))
    }

    private val panels = mapOf(
        Tool.SOUND to panel(Tool.SOUND, soundText, listOf(soundButton), volumeRow),
        Tool.CAMERA to panel(Tool.CAMERA, cameraText, listOf(flip, cameraButton)),
        Tool.MICROPHONE to panel(Tool.MICROPHONE, microphoneText, listOf(microphoneButton)),
    )

    private val card = LinearLayout(context).apply {
        orientation = VERTICAL
        setPadding(dp(14), dp(12), dp(14), dp(12))
        background = pill(DashTheme.CARD, DashTheme.LINE, 24)
        addView(tabs, LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        // One on top of the other, so the card keeps its size, and the buttons their place.
        val stack = FrameLayout(context)
        for (p in panels.values) {
            stack.addView(p, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        }
        addView(stack, LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(10) })
        // Apart from the controls above it, so that it is not hit by mistake.
        val line = View(context).apply { setBackgroundColor(DashTheme.LINE) }
        addView(line, LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1)).apply { topMargin = dp(12) })
        val disconnect = button { actions.disconnect() }.apply { setText(R.string.disconnect) }
        addView(disconnect, LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(BUTTON_DP)).apply { topMargin = dp(12) })
        visibility = View.GONE
    }

    init {
        elevation = 6 * density
        head.setPadding(dp(HEAD_PAD_DP), dp(HEAD_PAD_DP), dp(HEAD_PAD_DP), dp(HEAD_PAD_DP))
        head.minimumWidth = dp(HEAD_DP)
        for (v in tabViews.values) {
            tabs.addView(v, LayoutParams(dp(HEAD_DP), dp(HEAD_DP)).apply {
                leftMargin = dp(8)
                rightMargin = dp(8)
            })
        }
        volumeRow.visibility = if (volume.fixed) View.GONE else View.VISIBLE
        addView(head, LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(HEAD_DP)))
        addView(card, LayoutParams(dp(CARD_DP), ViewGroup.LayoutParams.WRAP_CONTENT))
        addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> float.settle() }
        render()
    }

    fun show(s: SpeakerStatus) {
        val before = sound
        if (s == before) return
        sound = s
        soundButton.text = s.button
        turned(Tool.SOUND, s.state)
        if (before != null) toast(s.problem?.text)
    }

    fun show(s: WebcamStatus) {
        val before = camera
        if (s == before) return
        camera = s
        cameraText.text = s.text.ifEmpty { "Use this phone as a webcam" }
        flip.visibility = if (s.canFlip) View.VISIBLE else View.GONE
        turned(Tool.CAMERA, s.state)
        if (before != null) toast(s.problemText)
    }

    fun show(s: MicrophoneStatus) {
        val before = microphone
        if (s == before) return
        microphone = s
        microphoneText.text = s.text.ifEmpty { "Use this phone as a microphone" }
        turned(Tool.MICROPHONE, s.state)
        if (before != null) toast(s.problemText)
    }

    fun show(plugins: RunningPlugins) {
        state = state.copy(plugins = plugins)
        render()
    }

    private fun turned(tool: Tool, to: LinkState) {
        state = state.copy(on = if (to == LinkState.OFF) state.on - tool else state.on + tool)
        render()
        float.wake()
    }

    /** Why it stopped by itself; the closed bubble has no room for words. */
    private fun toast(problem: String?) {
        if (problem != null && !isOpen) Toast.makeText(context, problem, Toast.LENGTH_LONG).show()
    }

    fun open() {
        if (isOpen) return
        isOpen = true
        actions.onOpenChanged(true)
        chosen = state.first(Tool.entries.find { it.name == prefs.getString(KEY_TOOL, null) } ?: Tool.SOUND)
        volume.watch()
        showVolume()
        render()
        closeSoon()
    }

    fun close() {
        if (!isOpen) return
        isOpen = false
        actions.onOpenChanged(false)
        removeCallbacks(closeLater)
        volume.unwatch()
        render()
    }

    /** Nobody touches it any more: the page behind it comes back. */
    private fun closeSoon() {
        removeCallbacks(closeLater)
        postDelayed(closeLater, CLOSE_AFTER_MS)
    }

    private fun choose(tool: Tool) {
        chosen = tool
        prefs.edit().putString(KEY_TOOL, tool.name).apply()
        render()
    }

    private fun render() {
        if (chosen !in state.tools) chosen = Tool.SOUND
        float.fades = !isOpen && !state.capturing
        scrim.visibility = if (isOpen) View.VISIBLE else View.GONE
        card.visibility = scrim.visibility
        head.visibility = if (isOpen) View.GONE else View.VISIBLE
        renderHead()
        for ((tool, view) in tabViews) {
            val on = tool in state.on
            view.visibility = if (tool in state.tools) View.VISIBLE else View.GONE
            view.setColorFilter(iconColor(tool, on))
            view.background = pill(if (on) color(tool) else DashTheme.LINE, if (tool == chosen) DashTheme.TEXT else 0, HEAD_DP / 2)
            view.isSelected = tool == chosen
        }
        for ((tool, view) in panels) view.visibility = if (tool == chosen) View.VISIBLE else View.INVISIBLE
        val playable = state.plugins.phoneAudio || Tool.SOUND in state.on
        soundButton.visibility = if (playable) View.VISIBLE else View.GONE
        soundText.text = if (playable) sound?.text.orEmpty() else "Turned off on the computer"
        paint(soundButton, Tool.SOUND in state.on, DashTheme.MEDIA)
        for ((tool, view) in listOf(Tool.CAMERA to cameraButton, Tool.MICROPHONE to microphoneButton)) {
            view.text = if (tool in state.on) "Stop" else "Start"
            paint(view, tool in state.on, RED)
        }
    }

    /** Everything that is on, side by side; one plain button while nothing is. */
    private fun renderHead() {
        head.removeAllViews()
        val active = state.active
        val side = dp(HEAD_DP - 2 * HEAD_PAD_DP)
        if (active.isEmpty()) {
            head.addView(round(R.drawable.ic_tune).apply { setColorFilter(DashTheme.TEXT) }, LayoutParams(side, side))
        }
        for ((i, tool) in active.withIndex()) {
            val v = round(icon(tool)).apply {
                setColorFilter(iconColor(tool, on = true))
                background = pill(color(tool), 0, HEAD_DP / 2)
            }
            head.addView(v, LayoutParams(side, side).apply { if (i > 0) leftMargin = dp(HEAD_PAD_DP) })
        }
        head.background = pill(DashTheme.CARD, if (state.capturing) RED else DashTheme.MUTED, HEAD_DP / 2)
        contentDescription = listOf("Sound, camera and microphone")
            .plus(active.map { "${title(it)} on" }).joinToString(", ")
    }

    private fun showVolume() {
        val now = volume.index
        if (!slider.isPressed) slider.progress = now
        percent.text = context.getString(R.string.percent, volume.steps.percent(now))
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        if (isOpen) closeSoon()
        return super.dispatchTouchEvent(event)
    }

    @SuppressLint("ClickableViewAccessibility") // a tap goes through performClick
    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (isOpen) return true // between the buttons
        if (!float.onTouch(event) && event.actionMasked == MotionEvent.ACTION_UP) performClick()
        return true
    }

    override fun performClick(): Boolean {
        super.performClick()
        open()
        return true
    }

    override fun onDetachedFromWindow() {
        close()
        super.onDetachedFromWindow()
    }

    private fun panel(tool: Tool, status: TextView, buttons: List<View>, below: View? = null) = LinearLayout(context).apply {
        orientation = VERTICAL
        addView(TextView(context).apply {
            text = title(tool)
            setTextColor(DashTheme.TEXT)
            textSize = 16f
            typeface = Typeface.DEFAULT_BOLD
        })
        addView(status)
        val row = LinearLayout(context)
        for (b in buttons) {
            row.addView(b, LayoutParams(0, dp(BUTTON_DP), 1f).apply {
                leftMargin = dp(4)
                rightMargin = dp(4)
            })
        }
        addView(row, LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(10) })
        below?.let {
            addView(it, LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { topMargin = dp(8) })
        }
    }

    private fun statusText() = TextView(context).apply {
        setTextColor(DashTheme.MUTED)
        textSize = 13f
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
    }

    private fun round(image: Int) = ImageView(context).apply {
        scaleType = ImageView.ScaleType.CENTER_INSIDE
        setImageResource(image)
    }

    private fun button(onTap: () -> Unit) = TextView(context).apply {
        setTextColor(DashTheme.TEXT)
        textSize = 14f
        typeface = Typeface.DEFAULT_BOLD
        gravity = Gravity.CENTER
        maxLines = 1
        background = ripple(DashTheme.LINE)
        setOnClickListener { onTap() }
    }

    private fun step(sign: String, label: String, direction: Int) =
        button { volume.index = volume.steps.moved(volume.index, direction) }.apply {
            text = sign
            textSize = 22f
            contentDescription = label
        }

    private fun paint(button: TextView, on: Boolean, color: Int) {
        button.background = ripple(if (on) color else DashTheme.LINE)
        button.setTextColor(if (on && color == DashTheme.MEDIA) DashTheme.BG else DashTheme.TEXT)
    }

    private fun ripple(color: Int) = RippleDrawable(ColorStateList.valueOf(DashTheme.MUTED), pill(color, 0, BUTTON_DP / 2), null)

    private fun pill(fill: Int, border: Int, radiusDp: Int) = GradientDrawable().apply {
        setColor(fill)
        if (border != 0) setStroke(dp(2), border)
        cornerRadius = dp(radiusDp).toFloat()
    }

    private fun icon(tool: Tool) = when (tool) {
        Tool.SOUND -> R.drawable.ic_speaker
        Tool.CAMERA -> R.drawable.ic_camera
        Tool.MICROPHONE -> R.drawable.ic_microphone
    }

    private fun title(tool: Tool) = when (tool) {
        Tool.SOUND -> "Speaker"
        Tool.CAMERA -> "Webcam"
        Tool.MICROPHONE -> "Microphone"
    }

    private fun color(tool: Tool) = if (tool == Tool.SOUND) DashTheme.MEDIA else RED

    private fun iconColor(tool: Tool, on: Boolean) = if (on && tool == Tool.SOUND) DashTheme.BG else DashTheme.TEXT

    private fun dp(v: Int) = (v * density).toInt()

    private companion object {
        const val HEAD_DP = 52
        const val HEAD_PAD_DP = 6
        const val BUTTON_DP = 44
        const val CARD_DP = 320
        const val CLOSE_AFTER_MS = 10_000L
        const val KEY_TOOL = "tool"
        const val RED = 0xFFD92D3A.toInt()
        const val SCRIM = 0x99000000.toInt()
    }
}
