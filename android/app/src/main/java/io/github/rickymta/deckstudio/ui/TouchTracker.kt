package io.github.rickymta.deckstudio.ui

/** Gắn mỗi ngón với nút chạm lúc down; up thả đúng nút đó, không dò lại vị trí. */
class TouchTracker(
    private val onPress: (String) -> Unit,
    private val onRelease: (String) -> Unit,
    private val onCancel: (String) -> Unit,
) {
    private val byPointer = LinkedHashMap<Int, String>()

    /** [mode] of a button ("tap"/"hold"); used only by [cancelForSwipe]. */
    var modeOf: (String) -> String? = { null }

    fun down(pointerId: Int, buttonId: String?) {
        up(pointerId) // a stale button still mapped to this pointer must not stay pressed
        if (buttonId == null || byPointer.containsValue(buttonId)) return
        byPointer[pointerId] = buttonId
        onPress(buttonId)
    }

    fun up(pointerId: Int) {
        val id = byPointer.remove(pointerId) ?: return
        onRelease(id)
    }

    fun cancelAll() {
        val held = byPointer.values.toList()
        byPointer.clear()
        held.forEach(onRelease)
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
        held.forEach { if (modeOf(it) == "hold") onRelease(it) else onCancel(it) }
    }

    fun holdingHold(modeOf: (String) -> String?): Boolean = byPointer.values.any { modeOf(it) == "hold" }
}
