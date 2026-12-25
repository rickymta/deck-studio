package io.github.rickymta.deckstudio.protocol

import kotlinx.serialization.EncodeDefault
import kotlinx.serialization.KSerializer
import kotlinx.serialization.descriptors.PrimitiveKind
import kotlinx.serialization.descriptors.PrimitiveSerialDescriptor
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonClassDiscriminator
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.modules.SerializersModule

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
data class Press(val buttonId: String, val pageId: String? = null) : ClientMessage

@Serializable
@SerialName("release")
data class Release(val buttonId: String, val pageId: String? = null) : ClientMessage

@Serializable
@SerialName("ping")
data class Ping(val t: Long) : ClientMessage

@Serializable
@SerialName("subscribe")
data class Subscribe(val stats: Boolean, val procs: Boolean = false) : ClientMessage

@Serializable
@SerialName("todoSet")
data class TodoSet(val id: String, val done: Boolean) : ClientMessage

@Serializable
@SerialName("cancel")
data class Cancel(val buttonId: String, val pageId: String? = null) : ClientMessage

/** Phone battery level, sent after `welcome` and on every change (encrypted phase only). */
@Serializable
@SerialName("battery")
data class Battery(val pct: Int, val charging: Boolean) : ClientMessage

/** Asks the agent for the PNG behind a face hash (encrypted phase only). */
@Serializable
@SerialName("iconGet")
data class IconGet(val hash: String) : ClientMessage

/** Moves a slider (0-100); the agent ignores it if [pageId] is no longer the shown page. */
@Serializable
@SerialName("setLevel")
data class SetLevel(val buttonId: String, val pageId: String? = null, val value: Int) : ClientMessage

/** The visible slide's button grid starts on this deck page; null means the home page. */
@Serializable
@SerialName("deckPage")
data class DeckPage(val pageId: String? = null) : ClientMessage

/** Presses a media key on the computer: "playPause" | "next" | "prev". */
@Serializable
@SerialName("mediaCmd")
data class MediaCmd(val cmd: String) : ClientMessage

/** `mode` values this build knows; anything else decodes as "tap". */
object ButtonModeSerializer : KSerializer<String> {
    override val descriptor: SerialDescriptor = PrimitiveSerialDescriptor("ButtonMode", PrimitiveKind.STRING)
    override fun serialize(encoder: Encoder, value: String) = encoder.encodeString(value)
    override fun deserialize(decoder: Decoder): String =
        decoder.decodeString().let { if (it == "hold" || it == "slider" || it == "confirm") it else "tap" }
}

/** What a button shows besides its label. */
@OptIn(ExperimentalSerializationApi::class)
@Serializable
@JsonClassDiscriminator("kind")
sealed interface FaceView {
    @Serializable
    @SerialName("none")
    data object None : FaceView

    @Serializable
    @SerialName("image")
    data class Image(val hash: String) : FaceView

    @Serializable
    @SerialName("glyph")
    data class Glyph(val text: String) : FaceView
}

@OptIn(ExperimentalSerializationApi::class)
@Serializable
data class ButtonView(
    val id: String,
    val slot: Int,
    val label: String,
    @EncodeDefault val face: FaceView = FaceView.None,
    val bg: String,
    val fg: String,
    /** "tap" | "hold" | "slider" | "confirm"; absent or unknown decodes as tap. */
    @EncodeDefault @Serializable(with = ButtonModeSerializer::class) val mode: String = "tap",
    /** Toggle state (wave B). */
    @EncodeDefault val on: Boolean = false,
    /** Action cannot run right now (wave B). */
    @EncodeDefault val unavailable: Boolean = false,
    /** Slider position 0-100; only for `mode=slider`. */
    val level: Int? = null,
)

/**
 * Changed state of one button. `on` and `unavailable` are always present; any other field
 * that is null means "keep what you have".
 */
@Serializable
data class ButtonState(
    val id: String,
    val on: Boolean,
    val unavailable: Boolean,
    val level: Int? = null,
    val face: FaceView? = null,
    val bg: String? = null,
    val label: String? = null,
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
    /** The page asked for with [DeckPage]: which grids this layout is for. Null: the home page. */
    val root: String? = null,
) : ServerMessage

@Serializable
@SerialName("state")
data class State(val buttons: List<ButtonState>) : ServerMessage

/** `png` is base64url without padding. */
@Serializable
@SerialName("icon")
data class Icon(val hash: String, val png: String) : ServerMessage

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
    /** `"HH:MM"`, only with [due]; omitted from the wire when null. */
    val dueTime: String? = null,
    val done: Boolean,
    val order: Long,
)

@Serializable
@SerialName("agenda")
data class Agenda(val todos: List<Todo>) : ServerMessage

/** Reminder and battery-alert settings pushed by the agent; defaults match the agent's. */
@OptIn(ExperimentalSerializationApi::class)
@Serializable
@SerialName("alerts")
data class Alerts(
    @EncodeDefault val todoReminders: Boolean = true,
    @EncodeDefault val leadMinutes: Int = 30,
    @EncodeDefault val dayTime: String = "09:00",
    @EncodeDefault val batteryAlerts: Boolean = true,
    @EncodeDefault val batteryFirst: Int = 20,
    @EncodeDefault val batterySecond: Int = 10,
) : ServerMessage

/** One widget on the 12 x 6 grid; [options] stays raw, each widget type reads its own. */
@OptIn(ExperimentalSerializationApi::class)
@Serializable
data class WidgetDef(
    val id: String,
    val type: String,
    val x: Int,
    val y: Int,
    val w: Int,
    val h: Int,
    @EncodeDefault val options: JsonObject = JsonObject(emptyMap()),
)

@Serializable
data class PanelPage(val id: String, val name: String, val widgets: List<WidgetDef>)

/** The user's widget pages (enabled ones only, in order). */
@Serializable
@SerialName("panel")
data class Panel(val pages: List<PanelPage>) : ServerMessage

@Serializable
data class ProcEntry(val name: String, val cpuPct: Float, val memMB: Long)

@Serializable
@SerialName("procs")
data class Procs(val byCpu: List<ProcEntry>, val byMem: List<ProcEntry>) : ServerMessage

/**
 * What the computer is playing; [none] alone means nothing is. [at] is the agent clock (ms) when
 * [positionMs] was read, [art] the icon hash of the cover.
 */
@Serializable
@SerialName("media")
data class Media(
    val none: Boolean = false,
    val app: String = "",
    val title: String = "",
    val artist: String = "",
    val album: String = "",
    val playing: Boolean = false,
    val positionMs: Long = 0,
    val durationMs: Long = 0,
    val at: Long = 0,
    val art: String? = null,
) : ServerMessage

/** `/audio` only: the format of the sound frames that follow. */
@Serializable
@SerialName("speaker")
data class SpeakerFormat(val sampleRate: Int, val channels: Int, val frameMs: Int) : ServerMessage

/** The user turned this phone's speaker on from the computer. */
@Serializable
@SerialName("speakerStart")
data object SpeakerStart : ServerMessage

/** `/audio` only: the user disconnected this phone on the computer; it must not come back by itself. */
@Serializable
@SerialName("speakerStop")
data object SpeakerStop : ServerMessage

/** The plugins that run on the computer; again after every change. Computers up to v0.0.5 never send it. */
@Serializable
@SerialName("plugins")
data class Plugins(val ids: List<String>) : ServerMessage

/** A plugin has something for this phone; what [data] is depends on the plugin. */
@Serializable
@SerialName("pluginMessage")
data class PluginMessage(val plugin: String, val data: JsonElement) : ServerMessage

object Protocol {
    const val VERSION = 2

    /**
     * First byte of a decrypted message that is not JSON: sound on `/audio` (16-bit little-endian
     * PCM), the plugin's own data on `/plugin/<id>`.
     */
    const val DATA_FRAME: Byte = 1

    val json: Json = Json {
        classDiscriminator = "type"
        ignoreUnknownKeys = true
        serializersModule = SerializersModule {
            // A face kind this build does not know renders as a plain label instead of
            // dropping the whole layout.
            polymorphicDefaultDeserializer(FaceView::class) { FaceView.None.serializer() }
        }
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
