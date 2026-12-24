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
        assertEquals(0xFF07080C.toInt(), DashTheme.BG)
        assertEquals(0xFF2FD28A.toInt(), DashTheme.TEMP_OK)
        assertEquals(0xFFF5B942.toInt(), DashTheme.TEMP_WARM)
        assertEquals(0xFFF0525A.toInt(), DashTheme.TEMP_HOT)
    }

    @Test fun accentsMatchSpec() {
        assertEquals(0xFF12141B.toInt(), DashTheme.CARD)
        assertEquals(0xFF23262F.toInt(), DashTheme.LINE)
        assertEquals(0xFFF1F3F7.toInt(), DashTheme.TEXT)
        assertEquals(0xFF8B93A4.toInt(), DashTheme.MUTED)
        assertEquals(0xFF2DD4BF.toInt(), DashTheme.CPU)
        assertEquals(0xFF84CC16.toInt(), DashTheme.GPU)
        assertEquals(0xFFA78BFA.toInt(), DashTheme.RAM)
        assertEquals(0xFFF59E0B.toInt(), DashTheme.NET)
        assertEquals(0xFF60A5FA.toInt(), DashTheme.NET_UP)
        assertEquals(0xFFE879F9.toInt(), DashTheme.MEDIA)
        assertEquals(20f, DashTheme.CARD_RADIUS_DP, 0f)
    }

    @Test fun scaleFollowsTheWidgetsOwnSize() {
        assertEquals(1f, DashTheme.scale(200, 100, 1f), 0.001f)
        assertEquals(1f, DashTheme.scale(600, 300, 3f), 0.001f)
        assertEquals(1.5f, DashTheme.scale(800, 150, 1f), 0.001f) // the tighter side decides
        assertEquals(0.5f, DashTheme.scale(20, 20, 1f), 0.001f)
        assertEquals(3f, DashTheme.scale(2000, 1000, 1f), 0.001f)
        assertEquals(1f, DashTheme.scale(0, 0, 1f), 0.001f)
    }
}
