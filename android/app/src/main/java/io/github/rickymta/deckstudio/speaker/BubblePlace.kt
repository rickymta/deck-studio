package io.github.rickymta.deckstudio.speaker

/**
 * Where the sound bubble rests: at the left or right edge, [y] of the way down (0 top, 1 bottom),
 * so it finds the same spot again on a screen of another size.
 */
data class BubblePlace(val right: Boolean, val y: Float) {
    /** Left edge of the bubble in a parent [width] wide. */
    fun left(width: Int, size: Int, margin: Int): Int = if (right) width - size - margin else margin

    fun top(height: Int, size: Int, margin: Int): Int =
        margin + (y.coerceIn(0f, 1f) * room(height, size, margin)).toInt()

    override fun toString() = "${if (right) "R" else "L"}$y"

    companion object {
        val DEFAULT = BubblePlace(right = true, y = 0.5f)

        /** Where a bubble let go at [left], [top] comes to rest: the nearer side. */
        fun near(left: Float, top: Float, width: Int, height: Int, size: Int, margin: Int): BubblePlace {
            val y = (top - margin) / room(height, size, margin)
            return BubblePlace(left + size / 2f >= width / 2f, y.coerceIn(0f, 1f))
        }

        /** Reads what [toString] wrote. */
        fun parse(s: String?): BubblePlace {
            val y = s?.drop(1)?.toFloatOrNull()?.takeIf { it in 0f..1f } ?: return DEFAULT
            return BubblePlace(s[0] == 'R', y)
        }

        private fun room(height: Int, size: Int, margin: Int) = (height - size - 2 * margin).coerceAtLeast(1)
    }
}
