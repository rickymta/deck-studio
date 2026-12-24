package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import io.github.rickymta.deckstudio.panel.MemoryModel
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashTheme
import kotlin.math.max
import kotlin.math.min

/** Memory of the computer and its graphics card, and how full the disks are. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class MemoryWidget(context: Context, def: WidgetDef, data: PanelData) : WidgetView(context, def, data) {
    override val kinds = setOf(PanelData.Kind.STATS)

    private var model: MemoryModel? = null

    // Set in arrange(): sizes for text(), the rest in pixels.
    private var valueSize = 0f
    private var totalSize = 0f
    private var diskSize = 0f
    private var lineH = 0f
    private var barGap = 0f
    private var barH = 0f
    private var diskBarGap = 0f
    private var diskBarH = 0f

    /** From one row to the next. */
    private var pitch = 0f
    private var columnGap = 0f
    private var columnW = 0f
    private var diskNames: List<String> = emptyList()
    private var diskValues: List<String> = emptyList()

    override fun refresh(): Boolean {
        val next = MemoryModel.of(data.stats)
        if (next == model) return false
        model = next
        return true
    }

    override fun arrange() {
        val m = model ?: return
        val w = width.toFloat()
        val h = height.toFloat()
        val em = clampDp(min(h * 0.12f, w * 0.07f), 12f, 28f)
        valueSize = size(em)
        totalSize = valueSize * 0.62f
        lineH = max(em, labelLine)
        barGap = h * 0.03f
        barH = clampDp(h * 0.045f, 4f, 10f)
        val rowH = lineH + barGap + barH

        val diskEm = clampDp(min(h * 0.06f, w * 0.04f), 8f, 13f)
        diskSize = size(diskEm)
        diskBarGap = h * 0.02f
        diskBarH = clampDp(h * 0.025f, 3f, 5f)
        val room = h - 2 * pad
        pitch = if (m.disks.isEmpty()) {
            room - rowH // the last row stands at the bottom
        } else {
            val disksH = diskEm * LINE + diskBarGap + diskBarH
            rowH + (room - 2 * rowH - disksH) / 2
        }

        val n = m.disks.size
        columnGap = w * 0.04f
        columnW = if (n == 0) 0f else (w - 2 * pad - (n - 1) * columnGap) / n
        val between = w * 0.015f
        diskNames = m.disks.map { fit(it.name, diskSize, max(columnW - between - measure(it.value, diskSize), columnW * 0.4f)) }
        diskValues = m.disks.mapIndexed { i, d -> fit(d.value, diskSize, columnW - between - measure(diskNames[i], diskSize)) }
    }

    override fun onDraw(canvas: Canvas) {
        drawCard(canvas)
        val m = model ?: return
        for (i in m.rows.indices) drawRow(canvas, m.rows[i], pad + i * pitch)
        val top = pad + m.rows.size * pitch
        for (i in m.disks.indices) drawDisk(canvas, i, m.disks[i], pad + i * (columnW + columnGap), top)
    }

    private fun drawRow(c: Canvas, row: MemoryModel.Row, top: Float) {
        val cy = top + lineH / 2
        val right = width - pad
        labelAt(c, row.label, row.color, pad, cy - labelLine / 2)
        val y = baseline(cy, valueSize)
        val totalX = right - measure(row.total, totalSize)
        text(c, row.total, totalX, y, totalSize, DashTheme.MUTED)
        text(c, row.used, totalX - measure(row.used, valueSize, light = true), y, valueSize, DashTheme.TEXT, light = true)
        val barTop = top + lineH + barGap
        bar(c, pad, barTop, right, barTop + barH, row.share, row.color)
    }

    private fun drawDisk(c: Canvas, i: Int, disk: MemoryModel.Disk, left: Float, top: Float) {
        val line = u(diskSize) * LINE
        val y = baseline(top + line / 2, diskSize)
        val right = left + columnW
        text(c, diskNames[i], left, y, diskSize, DashTheme.TEXT)
        text(c, diskValues[i], right - measure(diskValues[i], diskSize), y, diskSize, DashTheme.MUTED)
        val barTop = top + line + diskBarGap
        bar(c, left, barTop, right, barTop + diskBarH, disk.share, disk.color)
    }
}
