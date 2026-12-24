package io.github.rickymta.deckstudio.panel.widgets

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Canvas
import io.github.rickymta.deckstudio.panel.PanelData
import io.github.rickymta.deckstudio.panel.ProcRows
import io.github.rickymta.deckstudio.panel.WidgetView
import io.github.rickymta.deckstudio.panel.string
import io.github.rickymta.deckstudio.protocol.WidgetDef
import io.github.rickymta.deckstudio.slides.DashTheme
import io.github.rickymta.deckstudio.slides.Format
import kotlin.math.min

/** The heaviest processes of the computer, as many as there is room for. */
@SuppressLint("ViewConstructor") // only ever created by WidgetFactory
class ProcessesWidget(context: Context, def: WidgetDef, data: PanelData) : WidgetView(context, def, data) {
    override val kinds = setOf(PanelData.Kind.PROCS)

    private val byMemory = def.options.string("sort") == "memory"
    private var rows: List<ProcRows.Row> = emptyList()

    // Set in arrange(): the size for text(), the rest in pixels.
    private var textSize = 0f
    private var listT = 0f
    private var rowH = 0f

    /** Names of the rows that fit. */
    private var names: List<String> = emptyList()

    override fun refresh(): Boolean {
        val next = ProcRows.of(data.procs, byMemory)
        if (next == rows) return false
        rows = next
        return true
    }

    override fun arrange() {
        val em = clampDp(min(width, height) * 0.064f, 9f, 15f)
        textSize = size(em)
        listT = belowLabel + height * 0.03f
        rowH = em * ROW
        val room = width - 2 * pad - em * (CPU_COLUMN + MEM_COLUMN)
        names = rows.take(ProcRows.fitting(height - pad - listT, rowH, rows.size)).map { fit(it.name, textSize, room) }
    }

    override fun onDraw(canvas: Canvas) {
        drawCard(canvas)
        label(canvas, if (byMemory) "Top memory" else "Top CPU", if (byMemory) DashTheme.RAM else DashTheme.CPU)
        if (rows.isEmpty()) {
            empty(canvas, Format.DASH)
            return
        }
        val right = width - pad
        val cpuRight = right - u(textSize) * MEM_COLUMN
        for (i in names.indices) {
            val y = baseline(listT + rowH * (i + 0.5f), textSize)
            text(canvas, names[i], pad, y, textSize, DashTheme.TEXT)
            text(canvas, rows[i].cpu, cpuRight - measure(rows[i].cpu, textSize), y, textSize, DashTheme.TEXT)
            text(canvas, rows[i].mem, right - measure(rows[i].mem, textSize), y, textSize, DashTheme.MUTED)
        }
    }

    private companion object {
        // Against the size of the text.
        const val ROW = 1.89f
        const val CPU_COLUMN = 3.8f
        const val MEM_COLUMN = 4.6f
    }
}
