package io.github.rickymta.deckstudio.webcam

import io.github.rickymta.deckstudio.protocol.Protocol
import java.nio.ByteBuffer
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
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
    private const val JSON: Byte = 0
    private const val PICTURE: Byte = 1
    private const val KEY_FRAME: Byte = 1

    /** [Protocol.DATA_FRAME], the kind, the flags and the time. */
    private const val PICTURE_HEADER = 3 + 8

    /** `pluginMessage` data on `/ws`: the user asked for this camera on the computer. */
    fun isStart(data: JsonElement): Boolean = (data as? JsonObject)?.string("type") == "start"

    /** Null for anything this version does not know. */
    fun decode(message: ByteArray): WebcamCommand? {
        if (message.size < 2 || message[0] != Protocol.DATA_FRAME || message[1] != JSON) return null
        val json = try {
            Json.parseToJsonElement(String(message, 2, message.size - 2, Charsets.UTF_8)) as? JsonObject
        } catch (_: SerializationException) {
            null
        } ?: return null
        return when (json.string("type")) {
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

    private fun JsonObject.string(key: String) = (this[key] as? JsonPrimitive)?.contentOrNull

    private fun JsonObject.int(key: String, range: IntRange) = (this[key] as? JsonPrimitive)?.intOrNull?.coerceIn(range)

    fun format(f: PictureFormat): ByteArray {
        val json = buildJsonObject {
            put("type", "format")
            put("codec", "h264")
            put("width", f.width)
            put("height", f.height)
            put("fps", f.fps)
            put("rotation", f.rotation)
            put("facing", f.facing.wire)
        }
        return byteArrayOf(Protocol.DATA_FRAME, JSON) + json.toString().toByteArray(Charsets.UTF_8)
    }

    /** One access unit; [config] (SPS and PPS, or nothing) goes in front of it. */
    fun picture(key: Boolean, ptsUs: Long, config: ByteArray, unit: ByteBuffer): ByteArray {
        val out = ByteArray(PICTURE_HEADER + config.size + unit.remaining())
        ByteBuffer.wrap(out)
            .put(Protocol.DATA_FRAME).put(PICTURE).put(if (key) KEY_FRAME else 0)
            .putLong(ptsUs)
            .put(config)
            .put(unit.duplicate())
        return out
    }
}
