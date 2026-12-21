package io.github.rickymta.deckstudio.protocol

import kotlinx.serialization.EncodeDefault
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
@SerialName("subscribe")
data class Subscribe(val stats: Boolean) : ClientMessage

@Serializable
@SerialName("todoSet")
data class TodoSet(val id: String, val done: Boolean) : ClientMessage

@Serializable
@SerialName("cancel")
data class Cancel(val buttonId: String) : ClientMessage

@OptIn(ExperimentalSerializationApi::class)
@Serializable
data class ButtonView(
    val id: String,
    val slot: Int,
    val label: String,
    val bg: String,
    val fg: String,
    /** "tap" | "hold"; absent from older v2 agents, so defaults to tap. */
    @EncodeDefault val mode: String = "tap",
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

@Serializable
@SerialName("slides")
data class Slides(val order: List<String>) : ServerMessage

@Serializable
data class CpuStats(
    val name: String,
    val loadPct: Double?,
    val clockMHz: Long?,
    val tempC: Double?,
    val powerW: Double?,
    val voltageV: Double?,
    val coreLoadPct: List<Double>,
)

@Serializable
data class GpuStats(
    val name: String,
    val loadPct: Double?,
    val tempC: Double?,
    val hotspotC: Double?,
    val powerW: Double?,
    val vramUsedMB: Long?,
    val vramTotalMB: Long?,
    val clockMHz: Long?,
)

@Serializable
data class RamStats(val usedMB: Long, val totalMB: Long)

@Serializable
data class DiskStats(val name: String, val usedGB: Long, val totalGB: Long)

@Serializable
data class NetStats(val downBps: Long, val upBps: Long)

@Serializable
@SerialName("stats")
data class Stats(
    val t: Long,
    val cpu: CpuStats,
    val gpu: GpuStats?,
    val ram: RamStats,
    val disks: List<DiskStats>,
    val net: NetStats,
) : ServerMessage

@Serializable
data class StatsPoint(
    val t: Long,
    val cpuLoadPct: Double?,
    val gpuLoadPct: Double?,
    val cpuTempC: Double?,
    val gpuTempC: Double?,
    val ramPct: Double?,
    val downBps: Long?,
    val upBps: Long?,
)

@Serializable
@SerialName("statsHistory")
data class StatsHistory(val intervalMs: Long, val points: List<StatsPoint>) : ServerMessage

@Serializable
data class WeatherPlace(val name: String, val country: String)

@Serializable
data class WeatherNow(val tempC: Double, val code: Int, val windKmh: Double, val isDay: Boolean)

@Serializable
data class WeatherDay(val date: String, val code: Int, val maxC: Double, val minC: Double)

@Serializable
@SerialName("weather")
data class Weather(
    val place: WeatherPlace,
    val current: WeatherNow,
    val daily: List<WeatherDay>,
    val updatedAt: Long,
) : ServerMessage

/** The agent dropped its cached weather (place cleared or changed): forget the shown one. */
@Serializable
@SerialName("weatherClear")
data object WeatherClear : ServerMessage

@Serializable
data class Todo(
    val id: String,
    val title: String,
    val note: String,
    val due: String?,
    val done: Boolean,
    val order: Long,
)

@Serializable
@SerialName("agenda")
data class Agenda(val todos: List<Todo>) : ServerMessage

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
