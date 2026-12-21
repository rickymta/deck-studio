package io.github.rickymta.deckstudio.slides

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import io.github.rickymta.deckstudio.protocol.Stats

/** Style B "Ô lớn": big tiles for CPU / GPU / RAM / disk, a network card and three temperature rings. */
class OverviewSlide(context: Context) : DashView(context) {
    private var stats: Stats? = null
    private var buf: StatsBuffer? = null
    private var shownVersion = -1

    // Derived once per data change (never in onDraw).
    private var cpuSeries: FloatArray? = null
    private var gpuSeries: FloatArray? = null
    private var downSeries: FloatArray? = null
    private var upSeries: FloatArray? = null
    private var netHi = 1024f
    private val xs = FloatArray(4)
    private val temps = arrayOfNulls<Float>(3)

    private fun rebuild() {
        val b = buf
        if (b == null) {
            cpuSeries = null; gpuSeries = null; downSeries = null; upSeries = null
            return
        }
        cpuSeries = b.series(5) { it.cpuLoadPct }
        gpuSeries = b.series(5) { it.gpuLoadPct }
        val d = b.series { it.downBps }
        val upv = b.series { it.upBps }
        downSeries = d
        upSeries = upv
        netHi = maxOf(d, upv).coerceAtLeast(1024f)
    }

    /** Drops the numbers of a previous session: every value reads "—" until new stats arrive. */
    fun clear() {
        stats = null
        rebuild()
        invalidate()
    }

    fun setBuffer(b: StatsBuffer) {
        buf = b
        if (b.version != shownVersion) {
            shownVersion = b.version
            rebuild()
            invalidate()
        }
    }

    /** Redraws only when the numbers or the history actually changed (t alone is not a change). */
    fun update(s: Stats, buf: StatsBuffer) {
        val old = stats
        val sameSeries = buf === this.buf && buf.version == shownVersion
        val same = old != null && old.copy(t = s.t) == s && sameSeries
        stats = s
        this.buf = buf
        shownVersion = buf.version
        if (!same) {
            // The chart arrays only depend on the buffer: new numbers alone just repaint text and rings.
            if (!sameSeries) rebuild()
            invalidate()
        }
    }

    override fun onDraw(c: Canvas) {
        c.drawColor(DashTheme.BG)
        val s = stats
        val pad = u(14f)
        val gap = u(12f)
        val cw = (width - 2 * pad - 3 * gap) / 4f
        val ch = (height - pad - u(24f) - gap) / 2f // room for the page dots
        if (cw <= 0f || ch <= 0f) return
        for (i in 0..3) xs[i] = pad + i * (cw + gap)
        val x = xs
        val y1 = pad
        val y2 = pad + ch + gap

        val cpu = s?.cpu
        val gpu = s?.gpu
        loadTile(c, x[0], y1, cw, ch, "CPU", DashTheme.CPU, cpu?.loadPct?.toFloat(),
            "${Format.tempC(cpu?.tempC?.toFloat())} · ${Format.ghz(cpu?.clockMHz?.toInt())}",
            cpuSeries)
        loadTile(c, x[1], y1, cw, ch, "GPU", DashTheme.GPU, gpu?.loadPct?.toFloat(),
            "${Format.tempC(gpu?.tempC?.toFloat())} · ${Format.watts(gpu?.powerW?.toFloat())}",
            gpuSeries)

        val ram = s?.ram
        val ramPct = if (ram != null && ram.totalMB > 0) ram.usedMB * 100f / ram.totalMB else null
        barTile(c, x[2], y1, cw, ch, "RAM", DashTheme.RAM, ramPct, if (ram == null) Format.DASH else Format.mb(ram.usedMB, ram.totalMB))

        val disk = s?.disks?.firstOrNull()
        val diskPct = if (disk != null && disk.totalGB > 0) disk.usedGB * 100f / disk.totalGB else null
        barTile(c, x[3], y1, cw, ch, "Disk", DashTheme.DISK, diskPct, if (disk == null) Format.DASH else Format.gb(disk.usedGB, disk.totalGB))

        networkTile(c, x[0], y2, 2 * cw + gap, ch, s)
        ringsTile(c, x[2], y2, 2 * cw + gap, ch, s)
    }

    private fun loadTile(c: Canvas, l: Float, t: Float, w: Float, h: Float, title: String, color: Int, pct: Float?, sub: String, series: FloatArray?) {
        card(c, l, t, l + w, t + h)
        val p = u(12f)
        text(c, title, l + p, t + p + u(11f), 15f, color, bold = true)
        val bigSize = 40f
        val baseY = t + p + u(11f) + u(8f) + u(bigSize) * 0.95f
        val bw = text(c, Format.whole(pct), l + p, baseY, bigSize, DashTheme.TEXT, light = true, maxW = w - 2 * p - u(22f))
        if (pct != null) text(c, "%", l + p + bw + u(2f), baseY, 18f, DashTheme.TEXT, light = true)
        text(c, sub, l + p, baseY + u(18f), 11f, DashTheme.MUTED, maxW = w - 2 * p)
        if (series != null) spark(c, series, l + p, t + h * 0.72f, l + w - p, t + h - u(10f), color, 0f, 100f, true)
    }

    private fun barTile(c: Canvas, l: Float, t: Float, w: Float, h: Float, title: String, color: Int, pct: Float?, sub: String) {
        card(c, l, t, l + w, t + h)
        val p = u(12f)
        text(c, title, l + p, t + p + u(11f), 15f, color, bold = true)
        val bigSize = 40f
        val baseY = t + p + u(11f) + u(8f) + u(bigSize) * 0.95f
        val bw = text(c, Format.whole(pct), l + p, baseY, bigSize, DashTheme.TEXT, light = true, maxW = w - 2 * p - u(22f))
        if (pct != null) text(c, "%", l + p + bw + u(2f), baseY, 18f, DashTheme.TEXT, light = true)
        val barTop = baseY + u(14f)
        bar(c, l + p, barTop, l + w - p, barTop + u(6f), pct?.div(100f), color)
        text(c, sub, l + p, barTop + u(22f), 11f, DashTheme.MUTED, maxW = w - 2 * p)
    }

    private fun networkTile(c: Canvas, l: Float, t: Float, w: Float, h: Float, s: Stats?) {
        card(c, l, t, l + w, t + h)
        val p = u(12f)
        text(c, "Network", l + p, t + p + u(11f), 15f, DashTheme.NET, bold = true)
        text(c, "Last hour", l + w - p, t + p + u(11f), 10f, DashTheme.MUTED, align = Paint.Align.RIGHT)
        val y = t + p + u(11f) + u(8f) + u(26f)
        val down = "↓ ${Format.rate(s?.net?.downBps)}"
        val dw = text(c, down, l + p, y, 24f, DashTheme.TEXT, light = true, maxW = w * 0.5f)
        text(c, "↑ ${Format.rate(s?.net?.upBps)}", l + p + dw + u(16f), y, 20f, DashTheme.MUTED, light = true, maxW = w * 0.4f)
        val d = downSeries
        val up = upSeries
        if (d != null && up != null) {
            val top = y + u(12f)
            val bot = t + h - u(10f)
            spark(c, d, l + p, top, l + w - p, bot, DashTheme.NET, 0f, netHi, true)
            spark(c, up, l + p, top, l + w - p, bot, DashTheme.MUTED, 0f, netHi, false, 1f)
        }
    }

    private fun ringsTile(c: Canvas, l: Float, t: Float, w: Float, h: Float, s: Stats?) {
        card(c, l, t, l + w, t + h)
        temps[0] = s?.cpu?.tempC?.toFloat()
        temps[1] = s?.gpu?.tempC?.toFloat()
        temps[2] = s?.gpu?.hotspotC?.toFloat()
        val labelH = u(22f)
        val r = ((h - labelH - u(16f)) / 2f).coerceAtMost(w / 6f - u(8f)).coerceAtLeast(u(10f))
        val cy = t + u(8f) + r + u(4f)
        for (i in 0..2) {
            val cx = l + w * (2 * i + 1) / 6f
            val v = temps[i]
            val col = DashTheme.tempColor(v)
            ring(c, cx, cy, r, 8f, v?.let { it / 100f }, col)
            text(c, Format.temp(v), cx, baseline(cy, 17f), 17f, col, bold = true, align = Paint.Align.CENTER, maxW = r * 1.5f)
            text(c, RING_NAMES[i], cx, cy + r + u(16f), 12f, DashTheme.MUTED, bold = true, align = Paint.Align.CENTER)
        }
    }

    private companion object {
        val RING_NAMES = arrayOf("CPU", "GPU", "Hotspot")
    }
}
