package io.github.rickymta.deckstudio.plugins

/**
 * Which parts of the phone app the computer's plugins allow. [ids] is null for a computer that does
 * not know plugins (up to v0.0.5): it has everything there was then, and neither webcam
 * nor microphone.
 */
data class RunningPlugins(private val ids: Set<String>? = null) {
    val phoneAudio: Boolean get() = ids == null || PHONE_AUDIO in ids
    val webcam: Boolean get() = ids != null && WEBCAM in ids
    val microphone: Boolean get() = ids != null && MICROPHONE in ids

    companion object {
        const val PHONE_AUDIO = "phone-audio"
        const val WEBCAM = "webcam"
        const val MICROPHONE = "microphone"
    }
}
