package io.github.rickymta.deckstudio.webcam

import kotlin.math.abs
import kotlin.math.ln

data class PictureSize(val width: Int, val height: Int)

/** Picks what a camera can do that is nearest to what was asked for, and which way is up. */
object CameraChoice {
    /** The nearest size; another shape of picture counts more than another number of pixels. */
    fun size(available: List<PictureSize>, width: Int, height: Int): PictureSize? = available
        .filter { it.width >= it.height && it.height > 0 }
        .minByOrNull {
            val pixels = ln(it.width.toDouble() * it.height / (width.toDouble() * height))
            val shape = ln(it.width.toDouble() / it.height / (width.toDouble() / height))
            abs(pixels) + SHAPE_WEIGHT * abs(shape)
        }

    /**
     * The range whose upper end is nearest to [fps], and of those the steadiest: the exposure may
     * not slow it down. In the unit of [ranges], which old phones count in thousandths.
     */
    fun fps(ranges: List<IntRange>, fps: Int): IntRange? =
        ranges.minWithOrNull(compareBy({ abs(perSecond(it) - fps) }, { -it.first }))

    /** Pictures per second at the upper end of [range]. */
    fun perSecond(range: IntRange): Int = if (range.last >= THOUSANDTHS) range.last / 1000 else range.last

    /**
     * How far a picture must be turned clockwise to be upright. [sensor] is SENSOR_ORIENTATION,
     * [held] how far the phone is turned clockwise from its natural position.
     */
    fun rotation(sensor: Int, held: Int, facing: Facing): Int =
        Math.floorMod(sensor + if (facing == Facing.FRONT) -held else held, 360)

    /**
     * [held] (0, 90, 180, 270) after the sensor said [degrees], which is negative while the phone
     * lies flat. Changes only well past the diagonal, so that a phone held askew does not flicker.
     */
    fun held(held: Int, degrees: Int): Int {
        if (degrees < 0) return held
        val away = abs(Math.floorMod(degrees - held + 180, 360) - 180)
        return if (away <= 45 + STICKY) held else (degrees + 45) / 90 * 90 % 360
    }

    private const val SHAPE_WEIGHT = 2
    private const val THOUSANDTHS = 1000
    private const val STICKY = 15
}

/** The camera to run: what the computer asked for last, and what was switched on the phone since. */
class WantedCamera {
    var current: CameraSettings? = null
        private set
    private var asked: Facing? = null

    /** The computer repeats its `facing` with every change; only another one overrules the phone. */
    fun fromComputer(s: CameraSettings): CameraSettings {
        val kept = current?.facing.takeIf { s.facing == asked }
        asked = s.facing
        return s.copy(facing = kept ?: s.facing).also { current = it }
    }

    fun flip(): CameraSettings? {
        current = current?.let { it.copy(facing = it.facing.other) }
        return current
    }
}
