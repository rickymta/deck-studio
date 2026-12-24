package io.github.rickymta.deckstudio.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class GridGeometryTest {
    private val g = GridGeometry(3, 5, 1000f, 600f, 10f)

    @Test fun hitsCells() {
        assertEquals(0, g.slotAt(15f, 15f))
        assertEquals(14, g.slotAt(985f, 580f))
    }

    @Test fun gapsAndOutsideMiss() {
        assertNull(g.slotAt(197f, 15f))
        assertNull(g.slotAt(15f, 198f))
        assertNull(g.slotAt(1001f, 595f))
        assertNull(g.slotAt(-1f, 10f))
    }

    @Test fun boxOfSlot6() {
        val b = g.box(6)
        assertEquals(202f, b.left, 0.01f)
        assertEquals(203.33f, b.top, 0.01f)
        assertEquals(394f, b.right, 0.01f)
        assertEquals(396.67f, b.bottom, 0.01f)
    }

    @Test fun outerCellsTouchTheEdges() {
        val first = g.box(0)
        val last = g.box(14)
        assertEquals(0f, first.left, 0.01f)
        assertEquals(0f, first.top, 0.01f)
        assertEquals(1000f, last.right, 0.01f)
        assertEquals(600f, last.bottom, 0.01f)
    }

    @Test fun rotationJustSwapsSize() {
        assertEquals(14, GridGeometry(3, 5, 600f, 1000f, 10f).slotAt(585f, 985f))
    }

    @Test fun edgesAreHalfOpen() {
        assertEquals(0, g.slotAt(0f, 0f))
        assertNull(g.slotAt(192f, 15f))
    }

    @Test fun rowBoxSpansAllColumnsOfTheSlotsRow() {
        val b = g.rowBox(7) // row 1
        val cell = g.box(7)
        assertEquals(0f, b.left, 0.01f)
        assertEquals(1000f, b.right, 0.01f)
        assertEquals(cell.top, b.top, 0.01f)
        assertEquals(cell.bottom, b.bottom, 0.01f)
    }
}
