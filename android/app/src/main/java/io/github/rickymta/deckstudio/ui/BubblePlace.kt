package io.github.rickymta.deckstudio.ui

/**
 * Where a floating button rests: at one edge of the screen, [along] of the way down or to the right
 * (0 to 1), so it finds the same spot again on a screen of another size.
 */
data class BubblePlace(val edge: Edge, val along: Float) {
    enum class Edge { LEFT, RIGHT, TOP, BOTTOM }

    fun left(width: Int, size: Int, margin: Int): Int = when (edge) {
        Edge.LEFT -> margin
        Edge.RIGHT -> width - size - margin
        else -> margin + (along * room(width, size, margin)).toInt()
    }

    fun top(height: Int, size: Int, margin: Int): Int = when (edge) {
        Edge.TOP -> margin
        Edge.BOTTOM -> height - size - margin
        else -> margin + (along * room(height, size, margin)).toInt()
    }

    override fun toString() = "${edge.name[0]}$along"

    companion object {
        /** Where something of [w] x [h] let go at [left], [top] comes to rest: the nearest edge. */
        fun near(left: Float, top: Float, width: Int, height: Int, w: Int, h: Int, margin: Int): BubblePlace {
            val edge = listOf(
                Edge.LEFT to left,
                Edge.RIGHT to width - w - left,
                Edge.TOP to top,
                Edge.BOTTOM to height - h - top,
            ).minByOrNull { it.second }!!.first
            val along = if (edge == Edge.LEFT || edge == Edge.RIGHT) {
                (top - margin) / room(height, h, margin)
            } else {
                (left - margin) / room(width, w, margin)
            }
            return BubblePlace(edge, along.coerceIn(0f, 1f))
        }

        /** Reads what [toString] wrote. */
        fun parse(s: String?, default: BubblePlace): BubblePlace {
            val edge = Edge.entries.find { it.name[0] == s?.firstOrNull() } ?: return default
            val along = s!!.drop(1).toFloatOrNull()?.takeIf { it in 0f..1f } ?: return default
            return BubblePlace(edge, along)
        }

        private fun room(length: Int, size: Int, margin: Int) = (length - size - 2 * margin).coerceAtLeast(1)
    }
}
