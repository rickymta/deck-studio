package io.github.rickymta.deckstudio.ui

/** Gắn mỗi ngón với nút chạm lúc down; up thả đúng nút đó, không dò lại vị trí. */
class TouchTracker(
    private val onPress: (String) -> Unit,
    private val onRelease: (String) -> Unit,
    private val onCancel: (String) -> Unit,
    private val now: () -> Long = { 0L },
    /** A confirm button's hold reached [READY_MS] (once per press): the view gives a short haptic. */
    private val onConfirmReady: (String) -> Unit = {},
) {
    private val byPointer = LinkedHashMap<Int, String>()
    private val pressedAt = HashMap<String, Long>()
    private val readyFired = HashSet<String>()

    /** [mode] of a button ("tap"/"hold"/"confirm"); used only by [cancelForSwipe]. */
    var modeOf: (String) -> String? = { null }

    fun down(pointerId: Int, buttonId: String?) {
        up(pointerId) // a stale button still mapped to this pointer must not stay pressed
        if (buttonId == null || byPointer.containsValue(buttonId)) return
        byPointer[pointerId] = buttonId
        onPress(buttonId)
        if (isConfirm(buttonId)) pressedAt[buttonId] = now() // stamped after the press went out
    }

    private fun isConfirm(id: String) = modeOf(id) == "confirm"

    private fun forget(id: String) {
        pressedAt.remove(id)
        readyFired.remove(id)
    }

    /** 0..1 progress of a held confirm button; 0 when it is not held. */
    fun confirmProgress(id: String): Float {
        val t = pressedAt[id] ?: return 0f
        return ((now() - t).toFloat() / READY_MS).coerceIn(0f, 1f)
    }

    /** True while a confirm button is held and its ring is still filling or full. */
    fun confirming(): Boolean = pressedAt.isNotEmpty()

    /** True while some held confirm button's ring is still filling or its haptic is pending. */
    fun confirmAnimating(): Boolean = pressedAt.keys.any { confirmProgress(it) < 1f || it !in readyFired }

    /** Fires [onConfirmReady] once for each confirm button whose ring just filled. */
    fun tick() {
        for (id in pressedAt.keys.toList()) {
            if (confirmProgress(id) >= 1f && readyFired.add(id)) onConfirmReady(id)
        }
    }

    fun up(pointerId: Int) {
        val id = byPointer.remove(pointerId) ?: return
        val full = confirmProgress(id) >= 1f
        val confirm = isConfirm(id)
        forget(id)
        if (confirm) {
            if (full) onRelease(id) else onCancel(id)
        } else {
            onRelease(id)
        }
    }

    /** Lost UP, size change, ACTION_CANCEL: confirm buttons get `cancel` (never run the action). */
    fun cancelAll() {
        val held = byPointer.values.toList()
        byPointer.clear()
        held.forEach { if (isConfirm(it)) { forget(it); onCancel(it) } else onRelease(it) }
    }

    /**
     * The gesture became a swipe: send `cancel` (not `release`) for every held non-hold button
     * and forget it. Hold buttons stay held; a swipe is blocked while one is held anyway.
     */
    fun cancelForSwipe() {
        val it = byPointer.entries.iterator()
        val cancelled = ArrayList<String>()
        while (it.hasNext()) {
            val e = it.next()
            if (modeOf(e.value) != "hold") {
                cancelled += e.value
                forget(e.value)
                it.remove()
            }
        }
        cancelled.forEach(onCancel)
    }

    /**
     * A different page (or button set) replaces the layout: the agent releases everything itself,
     * so tap buttons get `cancel` (never `release`, which would run the action) and holds are released.
     */
    fun cancelAllForLayoutChange() {
        val held = byPointer.values.toList()
        byPointer.clear()
        held.forEach { forget(it); if (modeOf(it) == "hold") onRelease(it) else onCancel(it) }
    }

    fun holdingBlocksSwipe(modeOf: (String) -> String?): Boolean = byPointer.values.any { modeOf(it) == "hold" || modeOf(it) == "confirm" }

    companion object {
        /** The agent enforces 1500 ms between press and release arrival; the phone waits longer to absorb network jitter. */
        const val READY_MS = 1650L
    }
}
