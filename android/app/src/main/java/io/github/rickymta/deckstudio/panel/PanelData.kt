package io.github.rickymta.deckstudio.panel

import io.github.rickymta.deckstudio.protocol.Media
import io.github.rickymta.deckstudio.protocol.Procs
import io.github.rickymta.deckstudio.protocol.Stats
import io.github.rickymta.deckstudio.protocol.Todo
import io.github.rickymta.deckstudio.protocol.Weather
import io.github.rickymta.deckstudio.slides.StatsBuffer
import io.github.rickymta.deckstudio.speaker.SpeakerStatus

/**
 * Everything the widgets show, held once for all pages. The activity writes a field and then calls
 * [changed]; widgets read the fields when they draw. Main thread only.
 */
class PanelData {
    enum class Kind { STATUS, STATS, WEATHER, TODOS, PROCS, MEDIA, SPEAKER, CLOCK }

    // STATUS
    var agentName: String? = null
    var latencyMs: Long? = null

    /** The phone's own battery: percent, charging. */
    var battery: Pair<Int, Boolean>? = null

    // STATS
    var stats: Stats? = null
    val buffer = StatsBuffer()

    var weather: Weather? = null
    var todos: List<Todo> = emptyList()
    var procs: Procs? = null

    var media: Media? = null

    /** SystemClock.elapsedRealtime() when [media] arrived. */
    var mediaReceivedAt: Long = 0

    // SPEAKER
    /** This phone as the speaker of the computer; it has a connection of its own. */
    var speaker: SpeakerStatus = SpeakerStatus.OFF

    /** False when the plugin for it does not run on the computer. */
    var speakerAvailable = true

    private class Listener(val kinds: Set<Kind>, val onChange: () -> Unit)

    private val listeners = ArrayList<Listener>()

    /** Calls [onChange] after a change of any of [kinds]; returns the unsubscribe. */
    fun listen(kinds: Set<Kind>, onChange: () -> Unit): () -> Unit {
        val l = Listener(kinds, onChange)
        listeners += l
        return { listeners -= l }
    }

    fun changed(kind: Kind) {
        for (l in listeners.toList()) if (kind in l.kinds) l.onChange()
    }

    /** A new connection starts: nothing of the previous session may show. The battery and the speaker are the phone's own and stay. */
    fun clear() {
        agentName = null
        latencyMs = null
        stats = null
        buffer.clear()
        weather = null
        todos = emptyList()
        procs = null
        media = null
        mediaReceivedAt = 0
        for (l in listeners.toList()) l.onChange()
    }
}
