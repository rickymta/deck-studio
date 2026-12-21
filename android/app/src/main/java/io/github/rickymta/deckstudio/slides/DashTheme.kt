package io.github.rickymta.deckstudio.slides

import kotlin.math.max
import kotlin.math.min

/** Dark tone shared by every slide (Global Constraints). Colours are plain ARGB Ints. */
object DashTheme {
    const val BG = 0xFF0B0D12.toInt()
    const val CARD = 0xFF151922.toInt()
    const val CARD2 = 0xFF1B2030.toInt()
    const val LINE = 0xFF262C3B.toInt()
    const val TEXT = 0xFFE8ECF4.toInt()
    const val MUTED = 0xFF8A93A6.toInt()
    const val CPU = 0xFF5B8CFF.toInt()
    const val GPU = 0xFF2FD28A.toInt()
    const val RAM = 0xFF2FD28A.toInt()
    const val DISK = 0xFFC86BFF.toInt()
    const val NET = 0xFF22D3EE.toInt()
    const val WARN = 0xFFF5B942.toInt()
    const val WEEKEND = 0xFFF08BB4.toInt()
    const val TEMP_OK = 0xFF2FD28A.toInt()
    const val TEMP_WARM = 0xFFF5B942.toInt()
    const val TEMP_HOT = 0xFFF0525A.toInt()

    const val CARD_RADIUS_DP = 14f
    const val TILE_RADIUS_DP = 9f

    /** Temperature ring colour: green < 75 °C, amber from 75, red from 90, grey when unknown. */
    fun tempColor(c: Float?): Int = when {
        c == null || c.isNaN() -> MUTED
        c >= 90f -> TEMP_HOT
        c >= 75f -> TEMP_WARM
        else -> TEMP_OK
    }

    fun dp(v: Float, density: Float): Float = v * density

    /** Scale factor of a slide drawn for an 800 x 400 dp reference frame; keeps text proportional. */
    fun scale(widthPx: Int, heightPx: Int, density: Float): Float {
        if (widthPx <= 0 || heightPx <= 0 || density <= 0f) return 1f
        val s = min(widthPx / (800f * density), heightPx / (400f * density))
        return max(0.5f, min(3f, s))
    }
}
