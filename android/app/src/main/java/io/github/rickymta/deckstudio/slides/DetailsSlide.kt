package io.github.rickymta.deckstudio.slides

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import io.github.rickymta.deckstudio.protocol.Stats
import kotlin.math.min

/** The computer-stats slide: CPU and GPU cards (temperature gauge + 4 tiles), then RAM, disk, and a last-hour network chart. */
class DetailsSlide(context: Context) : DashView(context) {
    private var stats: Stats? = null
    private var buf: StatsBuffer? = null
    private var shownVersion = -1

    // Derived once per data change (never in onDraw).
    private var cpuTemp: FloatArray? = null
    private var gpuTemp: FloatArray? = null
    private var down: FloatArray? = null
    private var up: FloatArray? = null
    private var netHi = 1024f
    private var cpuTiles: List<Tile> = emptyList()
    private var gpuTiles: List<Tile> = emptyList()

    private var cpuLoad: FloatArray? = null
    private var gpuLoad: FloatArray? = null

    private var battery: BatteryChip.Model? = null

    /** Latest phone battery reading (from DeckActivity's existing receiver). */
    fun setBattery(level: Int, charging: Boolean) {
        val m = BatteryChip.of(level, charging)
        if (m == battery) return
        battery = m
        invalidate()
    }

    private fun rebuild() {
        rebuildSeries()
        rebuildTiles()
    }

    /** The chart arrays: only when the history buffer changed, never on a plain new sample. */
    private fun rebuildSeries() {
        val b = buf
        cpuTemp = b?.series(5) { it.cpuTempC }
        gpuTemp = b?.series(5) { it.gpuTempC }
        cpuLoad = b?.series(5) { it.cpuLoadPct }
        gpuLoad = b?.series(5) { it.gpuLoadPct }
        if (b != null) {
            // The network chart shows the whole buffer (720 points x 5 s = the last hour).
            val d = b.series { it.downBps }
            val upv = b.series { it.upBps }
            down = d
            up = upv
            netHi = maxOf(d, upv).coerceAtLeast(1024f)
        } else {
            down = null
            up = null
        }
    }

    /** Text values from the latest stats, reusing the cached series. */
    private fun rebuildTiles() {
        val s = stats
        val cpu = s?.cpu
        val gpu = s?.gpu
        cpuTiles = listOf(
            Tile("Load", Format.pct(cpu?.loadPct?.toFloat()), cpuLoad, 100f),
            Tile("Power", Format.watts(cpu?.powerW?.toFloat())),
            Tile("Clock", Format.ghz(cpu?.clockMHz?.toInt())),
            Tile("Voltage", Format.volts(cpu?.voltageV?.toFloat())),
        )
        gpuTiles = listOf(
            Tile("Load", Format.pct(gpu?.loadPct?.toFloat()), gpuLoad, 100f),
            Tile("Power", Format.watts(gpu?.powerW?.toFloat())),
            Tile("Hot spot", Format.temp(gpu?.hotspotC?.toFloat()), valueColor = DashTheme.tempColor(gpu?.hotspotC?.toFloat())),
            Tile("VRAM", Format.mb(gpu?.vramUsedMB, gpu?.vramTotalMB),
                barFrac = if (gpu?.vramUsedMB != null && gpu.vramTotalMB != null && gpu.vramTotalMB > 0) gpu.vramUsedMB * 1f / gpu.vramTotalMB else null),
        )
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
            if (!sameSeries) rebuildSeries()
            rebuildTiles()
            invalidate()
        }
    }

    override fun onDraw(c: Canvas) {
        c.drawColor(DashTheme.BG)
        val s = stats
        val pad = u(12f)
        val gap = u(10f)
        val bottomH = u(100f)
        val topH = height - pad - u(22f) - gap - bottomH
        val cw = (width - 2 * pad - gap) / 2f
        if (cw <= 0f || topH <= 0f) return

        val cpu = s?.cpu
        val gpu = s?.gpu
        deviceCard(c, pad, pad, cw, topH, "CPU", DashTheme.CPU, cpu?.name, cpu?.tempC?.toFloat(), cpuTemp, cpuTiles)
        val chipW = battery?.let { u(24f) + measure(it.text, 11f, bold = true) + (if (it.bolt) u(10f) else 0f) + u(8f) } ?: 0f
        deviceCard(c, pad + cw + gap, pad, cw, topH, "GPU", DashTheme.GPU, gpu?.name, gpu?.tempC?.toFloat(), gpuTemp, gpuTiles, reserveRight = chipW)
        battery?.let { batteryChip(c, pad + cw + gap + cw - u(11f), pad + u(11f), it) }

        val y = pad + topH + gap
        val w1 = (width - 2 * pad - 2 * gap) / 3.4f
        val ram = s?.ram
        val ramPct = if (ram != null && ram.totalMB > 0) ram.usedMB * 100f / ram.totalMB else null
        miniBar(c, pad, y, w1, bottomH, "RAM", DashTheme.RAM, ramPct, if (ram == null) Format.DASH else Format.mb(ram.usedMB, ram.totalMB))
        val disk = s?.disks?.firstOrNull()
        val diskPct = if (disk != null && disk.totalGB > 0) disk.usedGB * 100f / disk.totalGB else null
        miniBar(c, pad + w1 + gap, y, w1, bottomH, if (disk == null) "Disk" else "Disk ${disk.name}", DashTheme.DISK, diskPct,
            if (disk == null) Format.DASH else Format.gb(disk.usedGB, disk.totalGB))
        network(c, pad + 2 * (w1 + gap), y, width - pad - (pad + 2 * (w1 + gap)), bottomH, s)
    }

    private class Tile(val label: String, val value: String, val series: FloatArray? = null, val max: Float = 100f, val barFrac: Float? = null, val valueColor: Int = DashTheme.TEXT)

    private fun deviceCard(c: Canvas, l: Float, t: Float, w: Float, h: Float, tag: String, color: Int, name: String?, temp: Float?, tempSeries: FloatArray?, tiles: List<Tile>, reserveRight: Float = 0f) {
        card(c, l, t, l + w, t + h)
        val p = u(11f)
        val tagW = measure(tag, 10f, bold = true) + u(12f)
        card(c, l + p, t + p, l + p + tagW, t + p + u(17f), (color and 0x00FFFFFF) or 0x33000000, 5f, border = false)
        text(c, tag, l + p + u(6f), t + p + u(12.5f), 10f, color, bold = true)
        text(c, name ?: Format.DASH, l + p + tagW + u(8f), t + p + u(13f), 13f, DashTheme.TEXT, bold = true, maxW = w - 2 * p - tagW - u(8f) - reserveRight)

        val bodyTop = t + p + u(24f)
        val bodyH = t + h - p - bodyTop
        val gauge = min(bodyH, w * 0.34f)
        val gcx = l + p + gauge / 2f
        val gcy = bodyTop + bodyH / 2f
        val r = gauge / 2f - u(8f)
        if (r > u(10f)) {
            val tc = DashTheme.tempColor(temp)
            ring(c, gcx, gcy, r, 10f, temp?.let { it / 100f }, tc)
            text(c, Format.temp(temp), gcx, gcy + u(6f), 30f, tc, bold = true, align = Paint.Align.CENTER, maxW = r * 1.5f)
            text(c, "TEMP", gcx, gcy + u(20f), 9f, DashTheme.MUTED, align = Paint.Align.CENTER)
            val lo = tempSeries?.let { minOfOrNaN(it) } ?: Float.NaN
            val hi = tempSeries?.let { maxOfOrNaN(it) } ?: Float.NaN
            if (!lo.isNaN()) {
                text(c, "↓${Format.temp(lo)} ↑${Format.temp(hi)}", gcx, gcy + u(32f), 9f, DashTheme.MUTED, align = Paint.Align.CENTER, maxW = r * 1.7f)
            }
        }

        val tl = l + p + gauge + u(10f)
        val tg = u(6f)
        val tw = (l + w - p - tl - tg) / 2f
        val th = (bodyH - tg) / 2f
        for ((i, tile) in tiles.withIndex()) {
            val x = tl + (i % 2) * (tw + tg)
            val y = bodyTop + (i / 2) * (th + tg)
            tile(c, tile, x, y, tw, th, color)
        }
    }

    /** Battery outline + percent (+ bolt while charging), right-aligned at [right]. */
    private fun batteryChip(c: Canvas, right: Float, top: Float, m: BatteryChip.Model) {
        val color = BatteryChip.color(m.role)
        val textW = measure(m.text, 11f, bold = true)
        val h = u(17f)
        var x = right - textW
        text(c, m.text, x, top + u(12.5f), 11f, color, bold = true)
        if (m.bolt) {
            x -= u(10f)
            val cx = x + u(4f)
            val y = top + u(2f)
            seg(c, cx + u(2f), y, cx - u(2f), y + h / 2f - u(1f), color, 1.6f)
            seg(c, cx - u(2f), y + h / 2f - u(1f), cx + u(2f), y + h / 2f + u(1f), color, 1.6f)
            seg(c, cx + u(2f), y + h / 2f + u(1f), cx - u(2f), y + h - u(4f), color, 1.6f)
        }
        val bw = u(18f)
        val bh = u(10f)
        val l = x - u(4f) - bw
        val t = top + (h - bh) / 2f
        outline(c, l, t, l + bw, t + bh, color, 2f, 1.3f)
        seg(c, l + bw + u(1.5f), t + u(3f), l + bw + u(1.5f), t + bh - u(3f), color, 1.6f)
        val frac = (m.text.dropLast(1).toIntOrNull() ?: 0) / 100f
        if (frac > 0f) outline(c, l + u(1.5f), t + u(1.5f), l + u(1.5f) + (bw - u(3f)) * frac, t + bh - u(1.5f), color, 1f, 0.1f, fill = color)
    }

    private fun tile(c: Canvas, t: Tile, x: Float, y: Float, w: Float, h: Float, color: Int) {
        card(c, x, y, x + w, y + h, DashTheme.CARD2, DashTheme.TILE_RADIUS_DP, border = false)
        val p = u(8f)
        text(c, t.label.uppercase(), x + p, y + u(6f) + u(9f), 9f, DashTheme.MUTED)
        text(c, t.value, x + p, y + u(6f) + u(9f) + u(17f), 15f, t.valueColor, bold = true, maxW = w - 2 * p)
        val sb = y + h - u(5f)
        if (t.series != null) {
            spark(c, t.series, x + p, sb - u(16f), x + w - p, sb, color, 0f, t.max, false, 1.2f)
        } else if (t.barFrac != null) {
            bar(c, x + p, sb - u(5f), x + w - p, sb, t.barFrac, color)
        }
    }

    private fun miniBar(c: Canvas, l: Float, t: Float, w: Float, h: Float, title: String, color: Int, pct: Float?, sub: String) {
        card(c, l, t, l + w, t + h)
        val p = u(12f)
        text(c, title.uppercase(), l + p, t + p + u(8f), 10f, DashTheme.MUTED, maxW = w - 2 * p)
        val baseY = t + p + u(8f) + u(26f)
        val bw = text(c, Format.whole(pct), l + p, baseY, 24f, DashTheme.TEXT, bold = true)
        if (pct != null) text(c, "%", l + p + bw + u(2f), baseY, 14f, DashTheme.TEXT, bold = true)
        text(c, sub, l + w - p, baseY, 10f, DashTheme.MUTED, align = Paint.Align.RIGHT, maxW = w - 2 * p - bw - u(24f))
        bar(c, l + p, t + h - p - u(6f), l + w - p, t + h - p, pct?.div(100f), color)
    }

    private fun network(c: Canvas, l: Float, t: Float, w: Float, h: Float, s: Stats?) {
        card(c, l, t, l + w, t + h)
        val p = u(12f)
        text(c, "NETWORK", l + p, t + p + u(8f), 10f, DashTheme.MUTED)
        text(c, "Last hour", l + w - p, t + p + u(8f), 10f, DashTheme.MUTED, align = Paint.Align.RIGHT)
        text(c, "↓ ${Format.rate(s?.net?.downBps)} · ↑ ${Format.rate(s?.net?.upBps)}", l + p, t + p + u(21f), 10f, DashTheme.TEXT,
            maxW = w - 2 * p)
        val d = down
        val u2 = up
        if (d != null && u2 != null) {
            spark(c, d, l + p, t + p + u(28f), l + w - p, t + h - p, DashTheme.NET, 0f, netHi, true)
            spark(c, u2, l + p, t + p + u(28f), l + w - p, t + h - p, DashTheme.MUTED, 0f, netHi, false, 1f)
        }
    }
}
