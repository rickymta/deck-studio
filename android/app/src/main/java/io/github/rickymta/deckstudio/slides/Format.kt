package io.github.rickymta.deckstudio.slides

import java.util.Locale
import kotlin.math.roundToInt

/** Number formatting for the widgets. Every null / NaN becomes "—". Locale-independent digits. */
object Format {
    const val DASH = "—"

    private fun f(fmt: String, vararg a: Any?) = String.format(Locale.ROOT, fmt, *a)
    private fun bad(v: Float?) = v == null || v.isNaN() || v.isInfinite()

    /** "6.1 %" */
    fun pct(v: Float?): String = if (bad(v)) DASH else f("%.1f %%", v)

    /** Whole number for big tiles: "20". */
    fun whole(v: Float?): String = if (bad(v)) DASH else v!!.roundToInt().toString()

    /** "20%" */
    fun percent(v: Float?): String = if (bad(v)) DASH else "${whole(v)}%"

    /** "46°" */
    fun temp(v: Float?): String = if (bad(v)) DASH else "${v!!.roundToInt()}°"

    /** "46°C" */
    fun tempC(v: Float?): String = if (bad(v)) DASH else "${v!!.roundToInt()}°C"

    private fun trim(x: Double): String {
        val s = f("%.1f", x)
        return if (s.endsWith(".0")) s.dropLast(2) else s
    }

    /** "19.5 / 32 GB" (GB once total >= 1024 MB), "512 / 768 MB" below. */
    fun mb(used: Long?, total: Long?): String {
        if (used == null || total == null || used < 0 || total < 0) return DASH
        return if (total >= 1024) "${trim(used / 1024.0)} / ${trim(total / 1024.0)} GB" else "$used / $total MB"
    }

    /** "720 GB / 4 TB" for disks given in GB. */
    fun gb(used: Long?, total: Long?): String {
        if (used == null || total == null || used < 0 || total < 0) return DASH
        return if (total >= 1024) {
            "${if (used >= 1024) trim(used / 1024.0) + " TB" else "$used GB"} / ${trim(total / 1024.0)} TB"
        } else {
            "$used / $total GB"
        }
    }

    /** "850 B/s", "251 KB/s", "5.7 MB/s", "1.25 GB/s": steps of 1000, like the desktop's fmtRate. */
    fun rate(bps: Long?): String {
        if (bps == null || bps < 0) return DASH
        // The limits are where rounding would show a full 1000 of the smaller unit.
        return when {
            bps < 1000 -> "$bps B/s"
            bps < 999_500 -> f("%.0f KB/s", bps / 1e3)
            bps < 999_950_000 -> f("%.1f MB/s", bps / 1e6)
            else -> f("%.2f GB/s", bps / 1e9)
        }
    }

    /** "3.65 GHz"; below 1 GHz "800 MHz". */
    fun ghz(mhz: Int?): String = when {
        mhz == null || mhz < 0 -> DASH
        mhz < 1000 -> "$mhz MHz"
        else -> f("%.2f GHz", mhz / 1000.0)
    }

    /** "36.0 W" */
    fun watts(v: Float?): String = if (bad(v)) DASH else f("%.1f W", v)

    /** "1.244 V" */
    fun volts(v: Float?): String = if (bad(v)) DASH else f("%.3f V", v)
}
