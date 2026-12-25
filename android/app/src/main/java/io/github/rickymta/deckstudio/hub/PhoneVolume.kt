package io.github.rickymta.deckstudio.hub

import android.content.Context
import android.database.ContentObserver
import android.media.AudioManager
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import kotlin.math.roundToInt

/** The volume steps of a phone, 0 to [max]. */
class VolumeSteps(val max: Int) {
    fun percent(index: Int): Int = if (max <= 0) 0 else (index.coerceIn(0, max) * 100f / max).roundToInt()

    /** After one tap on the button for louder (1) or quieter (-1): one step, or [LEAST] percent if that is more. */
    fun moved(index: Int, direction: Int): Int {
        val by = (max * LEAST / 100f).roundToInt().coerceAtLeast(1)
        return (index + direction * by).coerceIn(0, max.coerceAtLeast(0))
    }

    private companion object {
        const val LEAST = 3
    }
}

/** How loud this phone plays, the same as its volume keys. [onChange] is also called for those. */
class PhoneVolume(private val context: Context, private val onChange: () -> Unit) {
    private val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
    val steps = VolumeSteps(audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC))

    /** Some devices leave the volume to what is plugged in. */
    val fixed: Boolean get() = audio.isVolumeFixed

    var index: Int
        get() = audio.getStreamVolume(AudioManager.STREAM_MUSIC)
        set(value) {
            try {
                audio.setStreamVolume(AudioManager.STREAM_MUSIC, value, 0)
            } catch (_: SecurityException) {
                // Do not disturb may forbid it; the shown value is read back.
            }
            onChange()
        }

    private val observer = object : ContentObserver(Handler(Looper.getMainLooper())) {
        override fun onChange(selfChange: Boolean) = this@PhoneVolume.onChange()
    }

    /** Android keeps the volume in its settings. */
    fun watch() = context.contentResolver.registerContentObserver(Settings.System.CONTENT_URI, true, observer)

    fun unwatch() = context.contentResolver.unregisterContentObserver(observer)
}
