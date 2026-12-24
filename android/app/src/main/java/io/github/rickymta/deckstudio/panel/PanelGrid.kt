package io.github.rickymta.deckstudio.panel

import kotlin.math.roundToInt

/** Plain pixel rectangle (android.graphics.Rect does nothing in JVM tests). */
data class PxRect(val left: Int, val top: Int, val right: Int, val bottom: Int) {
    val width: Int get() = right - left
    val height: Int get() = bottom - top
}

/** The 12 x 6 page grid. */
object PanelGrid {
    const val COLS = 12
    const val ROWS = 6

    private const val MARGIN_DP = 10f
    private const val GAP_DP = 8f
    private const val DOTS_DP = 18f

    /**
     * Pixel rect of a widget in a page area of widthPx x heightPx: 10 dp outer margin, 8 dp gap,
     * 18 dp bottom strip for the dots. Cell edges are rounded once and shared, so neighbours are
     * always exactly one gap apart.
     */
    fun rect(x: Int, y: Int, w: Int, h: Int, widthPx: Int, heightPx: Int, density: Float): PxRect {
        val margin = (MARGIN_DP * density).roundToInt()
        val gap = (GAP_DP * density).roundToInt()
        val dots = (DOTS_DP * density).roundToInt()
        val pitchX = ((widthPx - 2 * margin + gap) / COLS.toFloat()).coerceAtLeast(gap.toFloat())
        val pitchY = ((heightPx - 2 * margin - dots + gap) / ROWS.toFloat()).coerceAtLeast(gap.toFloat())
        fun edge(cell: Int, pitch: Float) = margin + (cell * pitch).roundToInt()
        val left = edge(x, pitchX)
        val top = edge(y, pitchY)
        return PxRect(
            left,
            top,
            (edge(x + w, pitchX) - gap).coerceAtLeast(left),
            (edge(y + h, pitchY) - gap).coerceAtLeast(top),
        )
    }
}
