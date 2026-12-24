package io.github.rickymta.deckstudio.panel

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull

// Reads widget options; one that is absent or of the wrong type means its default.

/** A world clock: what it is called and its IANA time zone. */
data class ZoneOption(val label: String, val tz: String)

fun JsonObject.flag(key: String, fallback: Boolean): Boolean =
    (this[key] as? JsonPrimitive)?.takeIf { !it.isString }?.booleanOrNull ?: fallback

fun JsonObject.string(key: String): String =
    (this[key] as? JsonPrimitive)?.takeIf { it.isString }?.content.orEmpty()

/** The `zones` of a world clock; one without a label is called by its id. */
fun JsonObject.zones(): List<ZoneOption> =
    (this["zones"] as? JsonArray).orEmpty().filterIsInstance<JsonObject>().map {
        val tz = it.string("tz")
        ZoneOption(it.string("label").ifEmpty { tz }, tz)
    }
