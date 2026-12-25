package io.github.rickymta.deckstudio.plugins

import io.github.rickymta.deckstudio.protocol.Protocol
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

/** What the plugins of `protocol/PLUGINS.md` have in common in their data. */
object PluginData {
    /** The kinds after [Protocol.DATA_FRAME]: a JSON object, or what the plugin streams. */
    const val JSON: Byte = 0
    const val STREAM: Byte = 1

    /** `pluginMessage` data on `/ws`: the user asked on the computer for what this phone has. */
    fun isStart(data: JsonElement): Boolean = (data as? JsonObject)?.type == "start"

    /** The object in a message on `/plugin/<id>`, null when it carries something else. */
    fun json(message: ByteArray): JsonObject? {
        if (message.size < 2 || message[0] != Protocol.DATA_FRAME || message[1] != JSON) return null
        return try {
            Json.parseToJsonElement(String(message, 2, message.size - 2, Charsets.UTF_8)) as? JsonObject
        } catch (_: SerializationException) {
            null
        }
    }

    fun message(json: JsonObject): ByteArray =
        byteArrayOf(Protocol.DATA_FRAME, JSON) + json.toString().toByteArray(Charsets.UTF_8)
}

val JsonObject.type: String? get() = string("type")

fun JsonObject.string(key: String): String? = (this[key] as? JsonPrimitive)?.contentOrNull
