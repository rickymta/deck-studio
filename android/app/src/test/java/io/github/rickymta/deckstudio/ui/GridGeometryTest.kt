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
        assertNull(g.slotAt(5f, 5f))
        assertNull(g.slotAt(203f, 15f))
        assertNull(g.slotAt(995f, 595f))
        assertNull(g.slotAt(-1f, 10f))
    }

    @Test fun boxOfSlot6() {
        val b = g.box(6)
        assertEquals(208f, b.left, 0.01f)
        assertEquals(206.67f, b.top, 0.01f)
        assertEquals(396f, b.right, 0.01f)
        assertEquals(393.33f, b.bottom, 0.01f)
    }

    @Test fun rotationJustSwapsSize() {
        assertEquals(14, GridGeometry(3, 5, 600f, 1000f, 10f).slotAt(585f, 985f))
    }

    @Test fun edgesAreHalfOpen() {
        assertEquals(0, g.slotAt(10f, 10f))
        assertNull(g.slotAt(198f, 15f))
    }

    @Test fun rowBoxSpansAllColumnsOfTheSlotsRow() {
        val b = g.rowBox(7) // row 1
        val cell = g.box(7)
        assertEquals(10f, b.left, 0.01f)
        assertEquals(990f, b.right, 0.01f)
        assertEquals(cell.top, b.top, 0.01f)
        assertEquals(cell.bottom, b.bottom, 0.01f)
    }
}
