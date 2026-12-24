package io.github.rickymta.deckstudio.slides

import org.junit.Assert.assertEquals
import org.junit.Test

class FormatTest {
    @Test fun nullShowsDash() {
        assertEquals("—", Format.pct(null))
        assertEquals("—", Format.temp(null))
        assertEquals("—", Format.mb(null, 32768))
        assertEquals("—", Format.mb(1, null))
        assertEquals("—", Format.rate(null))
        assertEquals("—", Format.ghz(null))
        assertEquals("—", Format.watts(null))
        assertEquals("—", Format.volts(null))
        assertEquals("—", Format.gb(null, null))
        assertEquals("—", Format.pct(Float.NaN))
        assertEquals("—", Format.whole(null))
    }

    @Test fun pctOneDecimal() = assertEquals("6.1 %", Format.pct(6.1f))

    @Test fun rateUnits() {
        assertEquals("999 B/s", Format.rate(999))
        assertEquals("850 B/s", Format.rate(850))
        assertEquals("251 KB/s", Format.rate(251_000))
        assertEquals("5.7 MB/s", Format.rate(5_700_000))
        assertEquals("1.25 GB/s", Format.rate(1_250_000_000))
    }

    @Test fun rateNeverShowsAFullNextUnit() {
        assertEquals("1 KB/s", Format.rate(1000))
        assertEquals("999 KB/s", Format.rate(999_499))
        assertEquals("1.0 MB/s", Format.rate(999_600))
        assertEquals("1.00 GB/s", Format.rate(999_960_000))
    }

    @Test fun percentIsWhole() {
        assertEquals("24%", Format.percent(23.5f))
        assertEquals("0%", Format.percent(0f))
        assertEquals("—", Format.percent(null))
    }

    @Test fun mbUsesGbFromOneGibibyte() {
        assertEquals("19.5 / 32 GB", Format.mb(19_968, 32_768))
        assertEquals("512 / 768 MB", Format.mb(512, 768))
        assertEquals("0.5 / 1 GB", Format.mb(512, 1024))
    }

    @Test fun tempRounds() {
        assertEquals("46°", Format.temp(45.5f))
        assertEquals("45°", Format.temp(45.4f))
        assertEquals("46°C", Format.tempC(46.2f))
    }

    @Test fun ghzAndWatts() {
        assertEquals("3.65 GHz", Format.ghz(3650))
        assertEquals("800 MHz", Format.ghz(800))
        assertEquals("36.0 W", Format.watts(36f))
        assertEquals("1.244 V", Format.volts(1.244f))
    }

    @Test fun gbPair() {
        assertEquals("720 GB / 4 TB", Format.gb(720, 4096))
        assertEquals("100 / 500 GB", Format.gb(100, 500))
        assertEquals("1.2 TB / 3.6 TB", Format.gb(1240, 3726))
    }
}
