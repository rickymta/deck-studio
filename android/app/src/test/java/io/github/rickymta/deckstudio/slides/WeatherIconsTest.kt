package io.github.rickymta.deckstudio.slides

import org.junit.Assert.assertEquals
import org.junit.Test

class WeatherIconsTest {
    @Test fun wmoCodesMapPerTable() {
        val expect = mapOf(
            0 to WxIcon.CLEAR, 1 to WxIcon.PARTLY, 2 to WxIcon.PARTLY, 3 to WxIcon.CLOUDY,
            45 to WxIcon.FOG, 48 to WxIcon.FOG,
            51 to WxIcon.DRIZZLE, 53 to WxIcon.DRIZZLE, 55 to WxIcon.DRIZZLE, 56 to WxIcon.DRIZZLE, 57 to WxIcon.DRIZZLE,
            61 to WxIcon.RAIN, 63 to WxIcon.RAIN, 65 to WxIcon.RAIN, 66 to WxIcon.RAIN, 67 to WxIcon.RAIN,
            80 to WxIcon.RAIN, 81 to WxIcon.RAIN, 82 to WxIcon.RAIN,
            71 to WxIcon.SNOW, 73 to WxIcon.SNOW, 75 to WxIcon.SNOW, 77 to WxIcon.SNOW, 85 to WxIcon.SNOW, 86 to WxIcon.SNOW,
            95 to WxIcon.STORM, 96 to WxIcon.STORM, 99 to WxIcon.STORM,
        )
        for ((code, icon) in expect) assertEquals("code $code", icon, WeatherIcons.forCode(code))
    }

    @Test fun unknownCodesAreCloudy() {
        for (code in listOf(999, -1, 4, 44, 50, 58, 60, 68, 70, 78, 79, 83, 84, 87, 94, 100)) {
            assertEquals("code $code", WxIcon.CLOUDY, WeatherIcons.forCode(code))
        }
    }

    @Test fun describesEachIconInEnglish() {
        assertEquals("Clear", WeatherIcons.label(WxIcon.CLEAR))
        assertEquals("Thunderstorm", WeatherIcons.label(WxIcon.STORM))
    }
}
