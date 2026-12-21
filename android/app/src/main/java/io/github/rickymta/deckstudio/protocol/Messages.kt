package io.github.rickymta.deckstudio.protocol

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonClassDiscriminator

@Serializable
data class Screen(val width: Int, val height: Int)

@OptIn(ExperimentalSerializationApi::class)
@Serializable
@JsonClassDiscriminator("type")
sealed interface ClientMessage

@Serializable
@SerialName("hello")
data class Hello(
    val protocol: Int,
    val deviceId: String,
    val appVersion: String,
    val screen: Screen,
    val nonceC: String,
) : ClientMessage

@Serializable
@SerialName("pair")
data class Pair(
    val deviceId: String,
    val deviceName: String,
    val nonce: String,
    val proof: String,
) : ClientMessage

@Serializable
@SerialName("auth")
data class Auth(val mac: String) : ClientMessage

@Serializable
@SerialName("press")
data class Press(val buttonId: String) : ClientMessage

@Serializable
@SerialName("release")
data class Release(val buttonId: String) : ClientMessage

@Serializable
@SerialName("ping")
data class Ping(val t: Long) : ClientMessage

@Serializable
data class ButtonView(
    val id: String,
    val slot: Int,
    val label: String,
    val bg: String,
    val fg: String,
)

@OptIn(ExperimentalSerializationApi::class)
@Serializable
@JsonClassDiscriminator("type")
sealed interface ServerMessage

@Serializable
@SerialName("welcome")
data class Welcome(val agentName: String, val agentVersion: String, val agentId: String) : ServerMessage

@Serializable
@SerialName("paired")
data class Paired(val agentId: String) : ServerMessage

@Serializable
@SerialName("challenge")
data class Challenge(val nonceS: String) : ServerMessage

@Serializable
@SerialName("layout")
data class Layout(
    val pageId: String,
    val rows: Int,
    val cols: Int,
    val buttons: List<ButtonView>,
) : ServerMessage

@Serializable
@SerialName("pong")
data class Pong(val t: Long) : ServerMessage

@Serializable
@SerialName("error")
data class ErrorMsg(val code: String, val message: String) : ServerMessage

object Protocol {
    const val VERSION = 2

    val json: Json = Json {
        classDiscriminator = "type"
        ignoreUnknownKeys = true
    }

    fun encode(m: ClientMessage): String = json.encodeToString(ClientMessage.serializer(), m)

    fun decodeClient(s: String): ClientMessage = json.decodeFromString(ClientMessage.serializer(), s)

    fun encodeServer(m: ServerMessage): String = json.encodeToString(ServerMessage.serializer(), m)

    /** Returns null for an unknown `type` or malformed JSON. */
    fun decodeServer(s: String): ServerMessage? =
        try {
            json.decodeFromString(ServerMessage.serializer(), s)
        } catch (_: kotlinx.serialization.SerializationException) {
            null
        } catch (_: IllegalArgumentException) {
            null
        }
}
