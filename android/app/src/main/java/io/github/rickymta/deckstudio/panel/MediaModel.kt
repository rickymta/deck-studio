package io.github.rickymta.deckstudio.panel

import io.github.rickymta.deckstudio.protocol.Media
import io.github.rickymta.deckstudio.slides.Format
import java.util.Locale
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/** What the "now playing" widget shows, and what a touch on it means. */
object MediaModel {
    const val PREV = "prev"
    const val PLAY_PAUSE = "playPause"
    const val NEXT = "next"

    data class View(
        val nothing: Boolean,
        val title: String,
        val subtitle: String,
        val app: String,
        val positionMs: Long,
        val durationMs: Long,
        /** 0-1; null when the length is not known. */
        val progress: Float?,
        val playing: Boolean,
        /** Icon hash of the cover. */
        val art: String?,
    ) {
        val label: String get() = if (nothing) "Now playing" else app
        val durationText: String get() = if (durationMs > 0) time(durationMs) else Format.DASH
    }

    private val NOTHING = View(true, "Nothing playing", "", "", 0, 0, null, false, null)

    /** [receivedAt] and [nowMs] are on the same clock; a playing track has moved on by their difference. */
    fun view(m: Media?, receivedAt: Long, nowMs: Long): View {
        if (m == null || m.none) return NOTHING
        val moved = m.positionMs + if (m.playing) max(0, nowMs - receivedAt) else 0
        val position = if (m.durationMs > 0) min(moved, m.durationMs) else moved
        return View(
            nothing = false,
            title = m.title,
            subtitle = listOf(m.artist, m.album).filter(String::isNotEmpty).joinToString(" · "),
            app = m.app,
            positionMs = position,
            durationMs = m.durationMs,
            progress = if (m.durationMs > 0) position.toFloat() / m.durationMs else null,
            playing = m.playing,
            art = m.art,
        )
    }

    /** "2:51", "1:02:03". */
    fun time(ms: Long): String {
        val s = ms / 1000
        val minutes = s / 60
        return if (minutes < 60) {
            String.format(Locale.ROOT, "%d:%02d", minutes, s % 60)
        } else {
            String.format(Locale.ROOT, "%d:%02d:%02d", minutes / 60, minutes % 60, s % 60)
        }
    }

    /** The transport button within [radius] of (x, y): their centres are at [cx] and [gap] to its left and right. */
    fun hit(x: Float, y: Float, cx: Float, cy: Float, gap: Float, radius: Float): String? {
        val dPrev = abs(x - (cx - gap))
        val dPlay = abs(x - cx)
        val dNext = abs(x - (cx + gap))
        val dx = min(dPlay, min(dPrev, dNext))
        val dy = y - cy
        return when {
            dx * dx + dy * dy > radius * radius -> null
            dx == dPlay -> PLAY_PAUSE
            dx == dPrev -> PREV
            else -> NEXT
        }
    }

    /** One finger's tap: it counts when it ends on the button it started on and nothing took it over. */
    class Tap {
        private var button: String? = null

        fun down(hit: String?) {
            button = hit
        }

        /** The gesture became a page swipe, or a second finger joined. */
        fun abandon() {
            button = null
        }

        /** The button that was tapped, when it was one. */
        fun up(hit: String?): String? {
            val started = button
            button = null
            return hit.takeIf { it == started }
        }
    }
}
