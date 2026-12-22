package io.github.rickymta.deckstudio.slides

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BatteryChipTest {
    @Test fun thresholds() {
        assertEquals(BatteryChip.Role.RED, BatteryChip.of(9, false).role)
        assertEquals(BatteryChip.Role.YELLOW, BatteryChip.of(10, false).role)
        assertEquals(BatteryChip.Role.YELLOW, BatteryChip.of(19, false).role)
        assertEquals(BatteryChip.Role.GREEN, BatteryChip.of(20, false).role)
    }

    @Test fun textAndBolt() {
        assertEquals("57%", BatteryChip.of(57, false).text)
        assertFalse(BatteryChip.of(57, false).bolt)
        assertTrue(BatteryChip.of(57, true).bolt)
        assertEquals("100%", BatteryChip.of(150, true).text)
        assertEquals("0%", BatteryChip.of(-3, false).text)
    }

    @Test fun carriesPct() { assertEquals(42, BatteryChip.of(42, false).pct) }

    @Test fun colorsFromTheme() {
        assertEquals(DashTheme.TEMP_OK, BatteryChip.color(BatteryChip.Role.GREEN))
        assertEquals(DashTheme.TEMP_WARM, BatteryChip.color(BatteryChip.Role.YELLOW))
        assertEquals(DashTheme.TEMP_HOT, BatteryChip.color(BatteryChip.Role.RED))
    }
}
