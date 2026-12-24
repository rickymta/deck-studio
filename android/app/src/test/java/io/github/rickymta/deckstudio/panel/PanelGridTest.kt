package io.github.rickymta.deckstudio.panel

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PanelGridTest {
    @Test fun full_grid_widget_fills_the_area_minus_margins() {
        assertEquals(PxRect(10, 10, 790, 372), PanelGrid.rect(0, 0, 12, 6, 800, 400, 1f))
        assertEquals(PxRect(20, 20, 1580, 744), PanelGrid.rect(0, 0, 12, 6, 1600, 800, 2f))
    }

    @Test fun neighbours_are_8dp_apart_and_share_edges_with_no_rounding_gap() {
        for (width in 799..803) {
            for (split in 1 until PanelGrid.COLS) {
                val left = PanelGrid.rect(0, 0, split, 6, width, 400, 1f)
                val right = PanelGrid.rect(split, 0, 12 - split, 6, width, 400, 1f)
                assertEquals(left.right + 8, right.left)
                assertEquals(width - 10, right.right)
            }
        }
        for (height in 399..404) {
            for (split in 1 until PanelGrid.ROWS) {
                val top = PanelGrid.rect(0, 0, 12, split, 800, height, 1f)
                val bottom = PanelGrid.rect(0, split, 12, 6 - split, 800, height, 1f)
                assertEquals(top.bottom + 8, bottom.top)
                assertEquals(height - 28, bottom.bottom)
            }
        }
    }

    @Test fun stacked_widgets_with_the_same_column_line_up() {
        val a = PanelGrid.rect(3, 0, 3, 2, 803, 401, 1.5f)
        val b = PanelGrid.rect(3, 2, 6, 4, 803, 401, 1.5f)
        assertEquals(a.left, b.left)
    }

    @Test fun an_area_smaller_than_the_margins_never_gives_a_negative_size() {
        val r = PanelGrid.rect(0, 0, 1, 1, 0, 0, 3f)
        assertTrue(r.right >= r.left && r.bottom >= r.top)
    }
}
