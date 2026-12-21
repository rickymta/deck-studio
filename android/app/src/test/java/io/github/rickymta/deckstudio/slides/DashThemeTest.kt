package io.github.rickymta.deckstudio.slides

import org.junit.Assert.assertEquals
import org.junit.Test

class DashThemeTest {
    @Test fun tempColorThresholds() {
        assertEquals(DashTheme.TEMP_OK, DashTheme.tempColor(74.9f))
        assertEquals(DashTheme.TEMP_WARM, DashTheme.tempColor(75f))
        assertEquals(DashTheme.TEMP_WARM, DashTheme.tempColor(89.9f))
        assertEquals(DashTheme.TEMP_HOT, DashTheme.tempColor(90f))
        assertEquals(DashTheme.MUTED, DashTheme.tempColor(null))
    }

    @Test fun colorsMatchSpec() {
        assertEquals(0xFF0B0D12.toInt(), DashTheme.BG)
        assertEquals(0xFF2FD28A.toInt(), DashTheme.TEMP_OK)
        assertEquals(0xFFF5B942.toInt(), DashTheme.TEMP_WARM)
        assertEquals(0xFFF0525A.toInt(), DashTheme.TEMP_HOT)
    }
}
