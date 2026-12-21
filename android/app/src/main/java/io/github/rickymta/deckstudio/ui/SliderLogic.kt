package io.github.rickymta.deckstudio.ui

import io.github.rickymta.deckstudio.protocol.ButtonView
import kotlin.math.abs
import kotlin.math.roundToInt

/** Pure slider logic: value mapping, 20 Hz throttle, "no snapping back" hold. Clock injected. */
object SliderLogic {
    /** Absolute position of [x] inside [left, left + width], clamped and rounded to 0..100. */
    fun valueAt(x: Float, left: Float, width: Float): Int {
        if (width <= 0f) return 0
        return ((x - left) / width * 100f).roundToInt().coerceIn(0, 100)
    }

    /** At most one value per [minIntervalMs]; the last dropped value is kept for [flush]/[due]. */
    class Throttle(val minIntervalMs: Long = 50, val now: () -> Long) {
        private var lastEmit: Long? = null
        private var pending: Int? = null

        fun offer(v: Int): Int? {
            val last = lastEmit
            val t = now()
            if (last == null || t - last >= minIntervalMs) {
                lastEmit = t
                pending = null
                return v
            }
            pending = v
            return null
        }

        /** The pending value once the interval has passed (for a timer while the finger rests). */
        fun due(): Int? {
            val p = pending ?: return null
            val last = lastEmit ?: return null
            if (now() - last < minIntervalMs) return null
            lastEmit = now()
            pending = null
            return p
        }

        fun flush(): Int? {
            val p = pending ?: return null
            pending = null
            lastEmit = now()
            return p
        }
    }

    /** Rejects the agent's echo of our own level while dragging and for [graceMs] after release. */
    class Hold(val graceMs: Long = 1500, val now: () -> Long) {
        private var down = false
        private var releasedAt: Long? = null

        fun dragging() { down = true; releasedAt = null }
        fun released() { down = false; releasedAt = now() }
        fun acceptRemote(): Boolean {
            if (down) return false
            val r = releasedAt ?: return true
            return now() - r >= graceMs
        }
    }
}

/** Where a finger-down on a grid cell goes. */
object TouchRouting {
    enum class Route { SLIDER, PRESS, NONE }

    /** An unavailable slider never opens; every other button presses (the agent decides). */
    fun routeDown(b: ButtonView?): Route = when {
        b == null -> Route.NONE
        b.mode == "slider" -> if (b.unavailable) Route.NONE else Route.SLIDER
        else -> Route.PRESS
    }
}

/**
 * State of the slider overlay: which slider row is open, the finger on it, the throttle and the
 * auto-close. Pure (clock and effects injected); the View only translates geometry and draws.
 */
class SliderController(
    private val now: () -> Long,
    private val send: (buttonId: String, value: Int) -> Unit,
    private val onChange: () -> Unit,
    private val idleCloseMs: Long = 1500,
    private val holdGraceMs: Long = 1500,
    private val touchSlop: Float = 0f,
) {
    enum class Down { NOT_OPEN, CONSUMED }

    var openId: String? = null
        private set
    var row: Box? = null
        private set
    /** Level shown while open (local; the agent's echo is rejected through [acceptRemote]). */
    var level: Int = 0
        private set

    private var pointer: Int? = null
    private var openX = 0f
    private var slopPassed = true
    private var lastTouch = 0L
    private var throttle = SliderLogic.Throttle(50, now)
    private val holds = HashMap<String, SliderLogic.Hold>()

    fun isOpen() = openId != null
    fun dragging() = pointer != null

    /** Opens the row for [id]; [pointer] is the finger that opened it (it only moves, never sets by tapping). */
    fun open(id: String, row: Box, currentLevel: Int, pointer: Int, x: Float = 0f) {
        close()
        openId = id
        this.row = row
        level = currentLevel
        throttle = SliderLogic.Throttle(50, now)
        beginDrag(pointer)
        openX = x
        slopPassed = false // the opening finger must move past the touch slop before it sets anything
        onChange()
    }

    /** A new finger: inside the open row it sets the value, outside it closes (and presses nothing). */
    fun down(pointerId: Int, x: Float, y: Float): Down {
        val r = row ?: return Down.NOT_OPEN
        if (openId == null) return Down.NOT_OPEN
        if (pointer != null) return Down.CONSUMED // one finger drives the slider
        if (x < r.left || x >= r.right || y < r.top || y >= r.bottom) {
            close()
            return Down.CONSUMED
        }
        beginDrag(pointerId)
        slopPassed = true
        set(x)
        return Down.CONSUMED
    }

    fun move(pointerId: Int, x: Float, y: Float) {
        if (pointerId != pointer || openId == null) return
        lastTouch = now()
        if (!slopPassed) {
            if (abs(x - openX) <= touchSlop) return
            slopPassed = true
        }
        set(x)
    }

    fun up(pointerId: Int) {
        if (pointerId != pointer) return
        endDrag()
    }

    /** The system cancelled the gesture: keep the last value, stop dragging. */
    fun cancelTouch() {
        if (pointer != null) endDrag()
    }

    /** Called by a timer while open: pushes a resting value out and closes after the idle time. */
    fun tick() {
        val id = openId ?: return
        if (pointer != null) {
            throttle.due()?.let { send(id, it) }
            return
        }
        if (now() - lastTouch >= idleCloseMs) close()
    }

    /** A new layout arrived: send the last value (old page's id is still the layout's) and close. */
    fun layoutChanged() = close()

    /** Shows the agent's level on the open overlay when the finger does not own the value. */
    fun remoteLevel(id: String, v: Int) {
        if (openId != id || pointer != null || !acceptRemote(id)) return
        level = v
        onChange()
    }

    fun acceptRemote(id: String): Boolean = holds[id]?.acceptRemote() ?: true

    fun close() {
        val id = openId ?: return
        throttle.flush()?.let { send(id, it) }
        if (pointer != null) holds[id]?.released()
        pointer = null
        openId = null
        row = null
        onChange()
    }

    private fun beginDrag(p: Int) {
        pointer = p
        lastTouch = now()
        openId?.let { holds.getOrPut(it) { SliderLogic.Hold(holdGraceMs, now) }.dragging() }
    }

    private fun endDrag() {
        val id = openId
        if (id != null) {
            throttle.flush()?.let { send(id, it) }
            holds[id]?.released()
        }
        pointer = null
        lastTouch = now()
        onChange()
    }

    private fun set(x: Float) {
        val id = openId ?: return
        val r = row ?: return
        level = SliderLogic.valueAt(x, r.left, r.right - r.left)
        throttle.offer(level)?.let { send(id, it) }
        onChange()
    }
}
