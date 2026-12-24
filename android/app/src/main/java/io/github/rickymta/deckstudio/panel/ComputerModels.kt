package io.github.rickymta.deckstudio.panel

import io.github.rickymta.deckstudio.protocol.DiskStats
import io.github.rickymta.deckstudio.protocol.GpuStats
import io.github.rickymta.deckstudio.protocol.Procs
import io.github.rickymta.deckstudio.protocol.Stats
import io.github.rickymta.deckstudio.protocol.StatsPoint
import io.github.rickymta.deckstudio.slides.DashTheme
import io.github.rickymta.deckstudio.slides.Format
import java.util.Locale
import kotlin.math.max

// What the widgets about the computer say, by the same rules as the desktop preview.

private fun percent(v: Double?) = Format.percent(v?.toFloat())
private fun temp(v: Double?) = Format.tempC(v?.toFloat())
private fun watts(v: Double) = "${Format.whole(v.toFloat())} W"

/** What a metric tile measures. [max] is the top of its chart; null fits it to the readings shown. */
enum class MetricSource(val label: String, val color: Int, val max: Float?, val pick: (StatsPoint) -> Number?) {
    CPU("CPU", DashTheme.CPU, 100f, { it.cpuLoadPct }),
    GPU("GPU", DashTheme.GPU, 100f, { it.gpuLoadPct }),
    RAM("RAM", DashTheme.RAM, 100f, { it.ramPct }),
    NET("Network", DashTheme.NET, null, { it.downBps }),
    CPU_TEMP("CPU temp", DashTheme.CPU, 100f, { it.cpuTempC }),
    GPU_TEMP("GPU temp", DashTheme.GPU, 100f, { it.gpuTempC });

    /** The big number with its unit and colour, and the muted line that goes with it. */
    data class Reading(val value: String, val sub: String, val color: Int = DashTheme.TEXT)

    fun read(s: Stats?): Reading {
        if (s == null) return Reading(Format.DASH, "")
        return when (this) {
            CPU -> Reading(percent(s.cpu.loadPct), temp(s.cpu.tempC))
            GPU -> Reading(percent(s.gpu?.loadPct), gpuSub(s.gpu))
            RAM -> {
                val (used, total) = Format.mb(s.ram.usedMB, s.ram.totalMB).split(" / ")
                Reading("$used ${total.substringAfter(' ')}", "/ $total")
            }
            NET -> Reading(Format.rate(s.net.downBps), "↑ ${Format.rate(s.net.upBps)}")
            CPU_TEMP -> temperature(s.cpu.tempC, s.cpu.loadPct)
            GPU_TEMP -> temperature(s.gpu?.tempC, s.gpu?.loadPct)
        }
    }

    private fun gpuSub(gpu: GpuStats?) = temp(gpu?.tempC) + gpu?.powerW?.let { " · ${watts(it)}" }.orEmpty()

    private fun temperature(c: Double?, load: Double?) =
        Reading(temp(c), "${percent(load)} load", DashTheme.tempColor(c?.toFloat()))

    companion object {
        /** By its wire name; the CPU for one that is absent or unknown. */
        fun of(name: String): MetricSource = when (name) {
            "gpu" -> GPU
            "ram" -> RAM
            "net" -> NET
            "cpuTemp" -> CPU_TEMP
            "gpuTemp" -> GPU_TEMP
            else -> CPU
        }
    }
}

/** What a chart shows: one line per entry of [picks], in the colour of the same place in [colors]. */
enum class ChartSource(val label: String, val max: Float?, val colors: List<Int>, val picks: List<(StatsPoint) -> Number?>) {
    CPU("CPU", 100f, listOf(DashTheme.CPU), listOf({ it.cpuLoadPct })),
    GPU("GPU", 100f, listOf(DashTheme.GPU), listOf({ it.gpuLoadPct })),
    NET("Network", null, listOf(DashTheme.NET, DashTheme.NET_UP), listOf({ it.downBps }, { it.upBps }));

    /** The hardware's name, its temperature and power as far as known, and the current value of each line. */
    data class Reading(val name: String, val chip: String, val values: List<String>)

    fun read(s: Stats?): Reading = when (this) {
        CPU -> Reading(s?.cpu?.name.orEmpty(), chip(s?.cpu?.tempC, s?.cpu?.powerW), listOf(percent(s?.cpu?.loadPct)))
        GPU -> Reading(s?.gpu?.name.orEmpty(), chip(s?.gpu?.tempC, s?.gpu?.powerW), listOf(percent(s?.gpu?.loadPct)))
        NET -> Reading("", "", listOf(Format.rate(s?.net?.downBps), Format.rate(s?.net?.upBps)))
    }

    private fun chip(tempC: Double?, powerW: Double?) =
        listOfNotNull(tempC?.let(::temp), powerW?.let(::watts)).joinToString(" · ")

    companion object {
        /** By its wire name; the CPU for one that is absent or unknown. */
        fun of(name: String): ChartSource = when (name) {
            "gpu" -> GPU
            "net" -> NET
            else -> CPU
        }
    }
}

/** The recent history as lines: [xs] is 1 for the newest point and 0 one time span before it. */
class Trace private constructor(val xs: FloatArray, val series: List<FloatArray>) {
    /** The highest reading there is to draw, at least 1 so that it can be the top of a chart. */
    val max: Float = series.fold(1f) { top, s -> s.fold(top) { m, v -> if (v.isNaN()) m else max(m, v) } }

    companion object {
        /** [points] are those of the last [spanMs]; a missing reading becomes NaN. */
        fun of(points: List<StatsPoint>, spanMs: Long, picks: List<(StatsPoint) -> Number?>): Trace {
            val end = points.lastOrNull()?.t ?: 0
            return Trace(
                FloatArray(points.size) { 1f - (end - points[it].t).toFloat() / spanMs },
                picks.map { pick -> FloatArray(points.size) { pick(points[it])?.toFloat() ?: Float.NaN } },
            )
        }
    }
}

/** The bars of the memory widget; a share of 0 is an empty bar. */
data class MemoryModel(val rows: List<Row>, val disks: List<Disk>) {
    /** [used] "21.8" stands before [total] " / 64 GB"; without a reading it is "—" and [total] empty. */
    data class Row(val label: String, val color: Int, val used: String, val total: String, val share: Float)

    data class Disk(val name: String, val value: String, val share: Float, val color: Int)

    companion object {
        private const val MAX_DISKS = 4
        private const val NEARLY_FULL = 0.9f

        fun of(s: Stats?): MemoryModel {
            val disks = s?.disks.orEmpty().take(MAX_DISKS)
            return MemoryModel(
                listOf(
                    row("RAM", DashTheme.RAM, s?.ram?.usedMB, s?.ram?.totalMB),
                    row("VRAM", DashTheme.GPU, s?.gpu?.vramUsedMB, s?.gpu?.vramTotalMB),
                ),
                disks.map { disk(it, narrow = disks.size > 2) },
            )
        }

        private fun share(used: Long?, total: Long?): Float =
            if (used == null || total == null || total <= 0) 0f else used.toFloat() / total

        private fun row(label: String, color: Int, used: Long?, total: Long?): Row {
            val text = Format.mb(used, total)
            val split = text.indexOf(" / ").takeIf { it >= 0 } ?: text.length
            return Row(label, color, text.substring(0, split), text.substring(split), share(used, total))
        }

        private fun disk(d: DiskStats, narrow: Boolean): Disk {
            val share = share(d.usedGB, d.totalGB)
            val value = if (narrow) Format.percent(share * 100) else Format.gb(d.usedGB, d.totalGB)
            return Disk(d.name, value, share, if (share >= NEARLY_FULL) DashTheme.TEMP_HOT else DashTheme.MUTED)
        }
    }
}

/** The rows of the process widget. */
object ProcRows {
    private const val MAX = 10

    data class Row(val name: String, val cpu: String, val mem: String)

    fun of(procs: Procs?, byMemory: Boolean): List<Row> =
        (if (byMemory) procs?.byMem else procs?.byCpu).orEmpty().take(MAX).map {
            Row(it.name, String.format(Locale.ROOT, "%.1f%%", it.cpuPct), memory(it.memMB))
        }

    private fun memory(mb: Long) = if (mb < 1024) "$mb MB" else String.format(Locale.ROOT, "%.1f GB", mb / 1024.0)

    /** How many of [count] rows fit whole into [room]. */
    fun fitting(room: Float, rowH: Float, count: Int): Int =
        if (rowH <= 0f) 0 else (room / rowH + ROUNDING).toInt().coerceIn(0, count)

    private const val ROUNDING = 0.01f
}
