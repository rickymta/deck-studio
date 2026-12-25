package io.github.rickymta.deckstudio.webcam

import io.github.rickymta.deckstudio.plugins.PluginData
import io.github.rickymta.deckstudio.plugins.string
import io.github.rickymta.deckstudio.plugins.type
import io.github.rickymta.deckstudio.protocol.Protocol
import java.nio.ByteBuffer
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.put

enum class Facing(val wire: String) {
    BACK("back"),
    FRONT("front");

    val other: Facing get() = if (this == BACK) FRONT else BACK
}

/** What the computer would like; the camera comes as near as it can. */
data class CameraSettings(val width: Int, val height: Int, val fps: Int, val bitrate: Int, val facing: Facing)

/** What the pictures really are. [rotation]: how far the computer turns them clockwise to be upright. */
data class PictureFormat(val width: Int, val height: Int, val fps: Int, val rotation: Int, val facing: Facing)

sealed interface WebcamCommand {
    data class Settings(val settings: CameraSettings) : WebcamCommand
    data object KeyFrame : WebcamCommand
    data object Stop : WebcamCommand
}

/** The plugin data on `/plugin/webcam`, see "Webcam" in `protocol/PLUGINS.md`. */
object WebcamProtocol {
    private const val KEY_FRAME: Byte = 1

    /** [Protocol.DATA_FRAME], the kind, the flags and the time. */
    private const val PICTURE_HEADER = 3 + 8

    /** Null for anything this version does not know. */
    fun decode(message: ByteArray): WebcamCommand? {
        val json = PluginData.json(message) ?: return null
        return when (json.type) {
            "settings" -> settings(json)?.let(WebcamCommand::Settings)
            "keyframe" -> WebcamCommand.KeyFrame
            "stop" -> WebcamCommand.Stop
            else -> null
        }
    }

    private fun settings(json: JsonObject): CameraSettings? {
        return CameraSettings(
            json.int("width", 160..3840) ?: return null,
            json.int("height", 120..2160) ?: return null,
            json.int("fps", 1..60) ?: return null,
            json.int("bitrate", 100_000..16_000_000) ?: return null,
            Facing.entries.find { it.wire == json.string("facing") } ?: return null,
        )
    }

    private fun JsonObject.int(key: String, range: IntRange) = (this[key] as? JsonPrimitive)?.intOrNull?.coerceIn(range)

    fun format(f: PictureFormat): ByteArray = PluginData.message(
        buildJsonObject {
            put("type", "format")
            put("codec", "h264")
            put("width", f.width)
            put("height", f.height)
            put("fps", f.fps)
            put("rotation", f.rotation)
            put("facing", f.facing.wire)
        },
    )

    /** One access unit; [config] (SPS and PPS, or nothing) goes in front of it. */
    fun picture(key: Boolean, ptsUs: Long, config: ByteArray, unit: ByteBuffer): ByteArray {
        val out = ByteArray(PICTURE_HEADER + config.size + unit.remaining())
        ByteBuffer.wrap(out)
            .put(Protocol.DATA_FRAME).put(PluginData.STREAM).put(if (key) KEY_FRAME else 0)
            .putLong(ptsUs)
            .put(config)
            .put(unit.duplicate())
        return out
    }
}
