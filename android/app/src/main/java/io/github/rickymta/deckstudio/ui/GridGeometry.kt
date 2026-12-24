package io.github.rickymta.deckstudio.ui

data class Box(val left: Float, val top: Float, val right: Float, val bottom: Float)

/**
 * Lưới ô giãn theo màn hình; ô là khoảng nửa mở [left, right) x [top, bottom). [gap] chỉ nằm giữa các ô:
 * ô ngoài cùng sát mép, thẳng hàng với các widget của trang khác.
 */
class GridGeometry(
    private val rows: Int,
    private val cols: Int,
    private val width: Float,
    height: Float,
    private val gap: Float,
) {
    private val cellW = (width - gap * (cols - 1)) / cols
    private val cellH = (height - gap * (rows - 1)) / rows

    fun slotAt(x: Float, y: Float): Int? {
        val c = (x / (cellW + gap)).let { Math.floor(it.toDouble()).toInt() }
        val r = (y / (cellH + gap)).let { Math.floor(it.toDouble()).toInt() }
        if (c !in 0 until cols || r !in 0 until rows) return null
        val b = box(r * cols + c)
        return if (x >= b.left && x < b.right && y >= b.top && y < b.bottom) r * cols + c else null
    }

    fun box(slot: Int): Box {
        val r = slot / cols
        val c = slot % cols
        val left = c * (cellW + gap)
        val top = r * (cellH + gap)
        return Box(left, top, left + cellW, top + cellH)
    }

    /** The whole row of [slot], edge to edge: the slider overlay's area. */
    fun rowBox(slot: Int): Box {
        val b = box(slot)
        return Box(0f, b.top, width, b.bottom)
    }
}
