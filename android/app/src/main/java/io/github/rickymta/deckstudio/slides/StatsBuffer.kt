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

    fun clear() {
        points.clear()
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
    fun series(minutes: Int, sel: (StatsPoint) -> Number?): FloatArray {
        val from = points.size - countFor(minutes)
        return FloatArray(points.size - from) { sel(points[from + it])?.toFloat() ?: Float.NaN }
    }

    /** The newest [n] minutes, copied exactly once. */
    fun lastMinutes(n: Int): List<StatsPoint> {
        val from = points.size - countFor(n)
        return List(points.size - from) { points[from + it] }
    }

    /** The points of the last [spanMs], counted from the newest one. */
    fun within(spanMs: Long): List<StatsPoint> {
        val from = (points.lastOrNull() ?: return emptyList()).t - spanMs
        return points.filter { it.t >= from }
    }

    private fun countFor(minutes: Int): Int =
        (minutes.toLong() * 60_000L / intervalMs).toInt().coerceIn(0, points.size)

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
