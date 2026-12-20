package io.github.rickymta.deckstudio.ui

/** Gắn mỗi ngón với nút chạm lúc down; up thả đúng nút đó, không dò lại vị trí. */
class TouchTracker(
    private val onPress: (String) -> Unit,
    private val onRelease: (String) -> Unit,
) {
    private val byPointer = LinkedHashMap<Int, String>()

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
}
