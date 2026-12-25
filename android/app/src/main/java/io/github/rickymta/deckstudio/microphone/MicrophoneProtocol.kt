package io.github.rickymta.deckstudio.microphone

import io.github.rickymta.deckstudio.plugins.PluginData
import io.github.rickymta.deckstudio.plugins.type
import io.github.rickymta.deckstudio.protocol.Protocol
import java.nio.ByteBuffer
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

sealed interface MicrophoneCommand {
    data class Settings(val noiseSuppression: Boolean) : MicrophoneCommand
    data object Stop : MicrophoneCommand
}

/** The plugin data on `/plugin/microphone`, see "Microphone" in `protocol/PLUGINS.md`. */
object MicrophoneProtocol {
    const val SAMPLE_RATE = 48_000
    const val FRAME_MS = 10

    /** One frame of mono 16-bit samples. */
    const val FRAME_BYTES = SAMPLE_RATE / 1000 * FRAME_MS * 2

    /** [Protocol.DATA_FRAME], the kind and the time. */
    private const val SOUND_HEADER = 2 + 8

    val FORMAT: ByteArray = PluginData.message(
        buildJsonObject {
            put("type", "format")
            put("codec", "pcm16")
            put("sampleRate", SAMPLE_RATE)
            put("channels", 1)
            put("frameMs", FRAME_MS)
        },
    )

    /** Null for anything this version does not know. */
    fun decode(message: ByteArray): MicrophoneCommand? {
        val json = PluginData.json(message) ?: return null
        return when (json.type) {
            "settings" -> (json["noiseSuppression"] as? JsonPrimitive)?.booleanOrNull?.let(MicrophoneCommand::Settings)
            "stop" -> MicrophoneCommand.Stop
            else -> null
        }
    }

    /** [samples] as Android records them, little-endian on every phone there is. */
    fun sound(ptsUs: Long, samples: ByteArray): ByteArray = ByteBuffer.allocate(SOUND_HEADER + samples.size)
        .put(Protocol.DATA_FRAME).put(PluginData.STREAM)
        .putLong(ptsUs)
        .put(samples)
        .array()
}
