package io.github.rickymta.deckstudio.slides

import kotlin.math.max
import kotlin.math.min

/** Dark tone shared by every page and widget. Colours are plain ARGB Ints. */
object DashTheme {
    const val BG = 0xFF07080C.toInt()
    const val CARD = 0xFF12141B.toInt()
    const val CARD2 = 0xFF1B2030.toInt()
    const val LINE = 0xFF23262F.toInt()
    const val TEXT = 0xFFF1F3F7.toInt()
    const val MUTED = 0xFF8B93A4.toInt()
    const val CPU = 0xFF2DD4BF.toInt()
    const val GPU = 0xFF84CC16.toInt()
    const val RAM = 0xFFA78BFA.toInt()
    const val DISK = 0xFFC86BFF.toInt()
    /** Network down; [NET_UP] is up. */
    const val NET = 0xFFF59E0B.toInt()
    const val NET_UP = 0xFF60A5FA.toInt()
    const val MEDIA = 0xFFE879F9.toInt()
    const val WARN = 0xFFF5B942.toInt()
    const val WEEKEND = 0xFFF08BB4.toInt()
    const val TEMP_OK = 0xFF2FD28A.toInt()
    const val TEMP_WARM = 0xFFF5B942.toInt()
    const val TEMP_HOT = 0xFFF0525A.toInt()

    const val CARD_RADIUS_DP = 20f
    const val TILE_RADIUS_DP = 9f

    /** Temperature ring colour: green < 75 °C, amber from 75, red from 90, grey when unknown. */
    fun tempColor(c: Float?): Int = when {
        c == null || c.isNaN() -> MUTED
        c >= 90f -> TEMP_HOT
        c >= 75f -> TEMP_WARM
        else -> TEMP_OK
    }

    fun dp(v: Float, density: Float): Float = v * density

    /** Scale factor of a widget drawn for a 200 x 100 dp reference cell; keeps text proportional to the widget. */
    fun scale(widthPx: Int, heightPx: Int, density: Float): Float {
        if (widthPx <= 0 || heightPx <= 0 || density <= 0f) return 1f
        val s = min(widthPx / (200f * density), heightPx / (100f * density))
        return max(0.5f, min(3f, s))
    }
}
