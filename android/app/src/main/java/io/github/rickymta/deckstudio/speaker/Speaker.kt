package io.github.rickymta.deckstudio.speaker

import android.content.Context
import io.github.rickymta.deckstudio.net.LinkControl
import io.github.rickymta.deckstudio.net.LinkState

/** The phone as the computer's speaker. */
object Speaker : LinkControl<SpeakerStatus>(SpeakerStatus.OFF, SpeakerService::class.java) {
    fun toggle(context: Context) {
        if (status.state == LinkState.OFF) start(context) else stop()
    }

    fun start(context: Context) {
        if (status.state == LinkState.OFF) startService(context)
    }
}
