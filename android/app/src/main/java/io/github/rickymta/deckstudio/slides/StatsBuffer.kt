package io.github.rickymta.deckstudio.slides

import io.github.rickymta.deckstudio.protocol.Stats
import io.github.rickymta.deckstudio.protocol.StatsPoint

/** Ring of the last [capacity] stats points (720 x 5 s = 1 h). Main thread only. */
class StatsBuffer(private val capacity: Int = 720) {
    private val points = ArrayDeque<StatsPoint>(capacity)

    /** Spacing of the stored points; [lastMinutes] and [addSampled] rely on it. */
    var intervalMs: Long = 5000L

    /** Bumped on every change so views can skip redrawing when nothing changed. */
    var version = 0
        private set

    val size: Int get() = points.size

    fun seed(points: List<StatsPoint>) {
        this.points.clear()
        for (p in points.takeLast(capacity)) this.points.addLast(p)
        version++
    }

    fun add(p: StatsPoint) {
        if (points.size >= capacity) points.removeFirst()
        points.addLast(p)
        version++
    }

    /** Live stats arrive every second: keep one point per [intervalMs]. Returns whether it was stored. */
    fun addSampled(p: StatsPoint): Boolean {
        val last = points.lastOrNull()
        if (last != null && p.t - last.t < intervalMs) return false
        add(p)
        return true
    }

    /** One value per point, NaN where the sensor was null. */
    fun series(sel: (StatsPoint) -> Number?): FloatArray = toSeries(points, sel)

    /** Same over the last [minutes] minutes only. */
    fun series(minutes: Int, sel: (StatsPoint) -> Number?): FloatArray = toSeries(lastMinutes(minutes), sel)

    fun lastMinutes(n: Int): List<StatsPoint> {
        val count = (n.toLong() * 60_000L / intervalMs).toInt().coerceAtLeast(0)
        return if (count >= points.size) points.toList() else points.toList().takeLast(count)
    }

    private fun toSeries(src: Collection<StatsPoint>, sel: (StatsPoint) -> Number?): FloatArray {
        val out = FloatArray(src.size)
        var i = 0
        for (p in src) out[i++] = sel(p)?.toFloat() ?: Float.NaN
        return out
    }

    companion object {
        fun pointOf(s: Stats): StatsPoint = StatsPoint(
            t = s.t,
            cpuLoadPct = s.cpu.loadPct,
            gpuLoadPct = s.gpu?.loadPct,
            cpuTempC = s.cpu.tempC,
            gpuTempC = s.gpu?.tempC,
            ramPct = if (s.ram.totalMB > 0) s.ram.usedMB * 100.0 / s.ram.totalMB else null,
            downBps = s.net.downBps,
            upBps = s.net.upBps,
        )
    }
}
