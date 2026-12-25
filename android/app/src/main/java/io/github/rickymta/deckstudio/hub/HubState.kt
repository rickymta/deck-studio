package io.github.rickymta.deckstudio.hub

import io.github.rickymta.deckstudio.plugins.RunningPlugins

/** What the floating bubble holds, in the order it shows them. */
enum class Tool { SOUND, CAMERA, MICROPHONE }

/** What the bubble offers and shows, from what runs on the computer and what is on here. */
data class HubState(val plugins: RunningPlugins = RunningPlugins(), val on: Set<Tool> = emptySet()) {
    /** The sound is always there: it also holds the volume of the phone. */
    val tools: List<Tool>
        get() = Tool.entries.filter {
            it in on || when (it) {
                Tool.SOUND -> true
                Tool.CAMERA -> plugins.webcam
                Tool.MICROPHONE -> plugins.microphone
            }
        }

    val active: List<Tool> get() = Tool.entries.filter { it in on }

    /** Something that the user must be able to see at any time is on. */
    val capturing: Boolean get() = Tool.CAMERA in on || Tool.MICROPHONE in on

    /** The one to open with: what captures, so that it can be stopped right away, else the [last] choice. */
    fun first(last: Tool): Tool {
        val captures = active.filter { it != Tool.SOUND }
        return when {
            captures.isNotEmpty() -> if (last in captures) last else captures.first()
            last in tools -> last
            else -> Tool.SOUND
        }
    }
}
