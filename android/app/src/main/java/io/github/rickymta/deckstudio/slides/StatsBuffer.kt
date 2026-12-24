package io.github.rickymta.deckstudio.slides

import io.github.rickymta.deckstudio.protocol.Stats
import io.github.rickymta.deckstudio.protocol.StatsPoint

/** Ring of the last [capacity] stats points (720 x 5 s = 1 h). Main thread only. */
class StatsBuffer(private val capacity: Int = 720) {
    private val points = ArrayDeque<StatsPoint>(capacity)

    /** Spacing of the stored points; [addSampled] relies on it. */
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

    /** The points of the last [spanMs], counted from the newest one. */
    fun within(spanMs: Long): List<StatsPoint> {
        val from = (points.lastOrNull() ?: return emptyList()).t - spanMs
        return points.filter { it.t >= from }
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
