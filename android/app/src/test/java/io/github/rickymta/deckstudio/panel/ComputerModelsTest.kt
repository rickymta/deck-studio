package io.github.rickymta.deckstudio.panel

import io.github.rickymta.deckstudio.protocol.CpuStats
import io.github.rickymta.deckstudio.protocol.DiskStats
import io.github.rickymta.deckstudio.protocol.GpuStats
import io.github.rickymta.deckstudio.protocol.NetStats
import io.github.rickymta.deckstudio.protocol.ProcEntry
import io.github.rickymta.deckstudio.protocol.Procs
import io.github.rickymta.deckstudio.protocol.RamStats
import io.github.rickymta.deckstudio.protocol.Stats
import io.github.rickymta.deckstudio.protocol.StatsPoint
import io.github.rickymta.deckstudio.slides.DashTheme
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ComputerModelsTest {
    private val gpu = GpuStats("Some GPU", 40.4, 61.0, null, 119.6, 4096, 12_288, null)
    private val stats = Stats(
        t = 0,
        cpu = CpuStats("Some CPU", 23.5, null, 52.6, 45.2, null, emptyList()),
        gpu = gpu,
        ram = RamStats(22_323, 65_536),
        disks = listOf(DiskStats("C:", 612, 931), DiskStats("D:", 3500, 3726)),
        net = NetStats(5_700_000, 251_000),
    )
    private val bare = stats.copy(cpu = stats.cpu.copy(loadPct = null, tempC = null, powerW = null), gpu = null)

    private fun metric(source: String, s: Stats? = stats) = MetricSource.of(source).read(s).let { it.value to it.sub }

    @Test fun metric_says_the_same_as_the_preview() {
        assertEquals("24%" to "53°C", metric("cpu"))
        assertEquals("40%" to "61°C · 120 W", metric("gpu"))
        assertEquals("21.8 GB" to "/ 64 GB", metric("ram"))
        assertEquals("5.7 MB/s" to "↑ 251 KB/s", metric("net"))
        assertEquals("53°C" to "24% load", metric("cpuTemp"))
        assertEquals("61°C" to "40% load", metric("gpuTemp"))
        assertEquals("512 MB" to "/ 768 MB", metric("ram", stats.copy(ram = RamStats(512, 768))))
    }

    @Test fun metric_shows_a_dash_for_a_missing_reading() {
        assertEquals("—" to "—", metric("cpu", bare))
        assertEquals("—" to "—", metric("gpu", bare))
        assertEquals("—" to "— load", metric("cpuTemp", bare))
        assertEquals("—" to "— load", metric("gpuTemp", bare))
        assertEquals("40%" to "61°C", metric("gpu", stats.copy(gpu = gpu.copy(powerW = null))))
        for (s in listOf("cpu", "gpu", "ram", "net", "cpuTemp", "gpuTemp")) assertEquals("—" to "", metric(s, null))
    }

    @Test fun metric_label_and_colours_by_source() {
        assertEquals(
            listOf("CPU", "GPU", "RAM", "Network", "CPU temp", "GPU temp"),
            listOf("cpu", "gpu", "ram", "net", "cpuTemp", "gpuTemp").map { MetricSource.of(it).label },
        )
        assertEquals(MetricSource.CPU, MetricSource.of(""))
        assertEquals(MetricSource.CPU, MetricSource.of("fan"))
        assertEquals(DashTheme.TEXT, MetricSource.CPU.read(stats).color)
        assertEquals(DashTheme.TEMP_OK, MetricSource.CPU_TEMP.read(stats).color)
        val hot = stats.copy(gpu = gpu.copy(tempC = 91.0))
        assertEquals(DashTheme.TEMP_HOT, MetricSource.GPU_TEMP.read(hot).color)
        assertEquals(DashTheme.TEXT, MetricSource.GPU_TEMP.read(null).color)
    }

    @Test fun chart_says_what_it_shows() {
        val cpu = ChartSource.of("")
        assertEquals("CPU", cpu.label)
        assertEquals(ChartSource.Reading("Some CPU", "53°C · 45 W", listOf("24%")), cpu.read(stats))
        assertEquals(ChartSource.Reading("Some GPU", "61°C · 120 W", listOf("40%")), ChartSource.of("gpu").read(stats))
        assertEquals(ChartSource.Reading("", "", listOf("5.7 MB/s", "251 KB/s")), ChartSource.of("net").read(stats))
    }

    @Test fun chart_leaves_missing_readings_out_of_the_chip() {
        assertEquals(ChartSource.Reading("Some CPU", "", listOf("—")), ChartSource.CPU.read(bare))
        assertEquals(ChartSource.Reading("", "", listOf("—")), ChartSource.GPU.read(bare))
        assertEquals("120 W", ChartSource.GPU.read(stats.copy(gpu = gpu.copy(tempC = null))).chip)
        assertEquals(ChartSource.Reading("", "", listOf("—")), ChartSource.CPU.read(null))
        assertEquals(ChartSource.Reading("", "", listOf("—", "—")), ChartSource.NET.read(null))
    }

    private fun pt(t: Long, down: Long?, up: Long? = null) = StatsPoint(t, null, null, null, null, null, down, up)

    @Test fun a_trace_places_points_by_time_against_the_newest() {
        val t = Trace.of(listOf(pt(50_000, 1), pt(75_000, null), pt(100_000, 3)), 100_000, listOf({ it.downBps }))
        assertArrayEquals(floatArrayOf(0.5f, 0.75f, 1f), t.xs, 1e-6f)
        assertEquals(1f, t.series[0][0], 0f)
        assertTrue(t.series[0][1].isNaN())
        assertEquals(3f, t.series[0][2], 0f)
    }

    @Test fun the_top_of_a_trace_is_its_highest_reading() {
        val picks = listOf<(StatsPoint) -> Number?>({ it.downBps }, { it.upBps })
        assertEquals(900f, Trace.of(listOf(pt(0, 5, 900), pt(5000, 300, null)), 10_000, picks).max, 0f)
        // Never 0: a quiet network is a flat line along the bottom.
        assertEquals(1f, Trace.of(listOf(pt(0, 0, 0)), 10_000, picks).max, 0f)
        assertEquals(1f, Trace.of(emptyList(), 10_000, picks).max, 0f)
    }

    @Test fun memory_rows() {
        val m = MemoryModel.of(stats)
        assertEquals(MemoryModel.Row("RAM", DashTheme.RAM, "21.8", " / 64 GB", 22_323f / 65_536), m.rows[0])
        assertEquals(MemoryModel.Row("VRAM", DashTheme.GPU, "4", " / 12 GB", 4096f / 12_288), m.rows[1])
    }

    @Test fun memory_without_readings_shows_dashes() {
        val none = MemoryModel.of(null)
        assertEquals(listOf("RAM", "VRAM"), none.rows.map { it.label })
        assertEquals(listOf("—" to "", "—" to ""), none.rows.map { it.used to it.total })
        assertEquals(listOf(0f, 0f), none.rows.map { it.share })
        assertTrue(none.disks.isEmpty())
        assertEquals("—", MemoryModel.of(bare).rows[1].used)
        val half = stats.copy(gpu = gpu.copy(vramTotalMB = null))
        assertEquals("—", MemoryModel.of(half).rows[1].used)
    }

    @Test fun up_to_two_disks_show_sizes_and_more_show_percents() {
        val two = MemoryModel.of(stats).disks
        assertEquals(listOf("612 / 931 GB", "3.4 TB / 3.6 TB"), two.map { it.value })
        assertEquals(listOf(DashTheme.MUTED, DashTheme.TEMP_HOT), two.map { it.color }) // the second is nearly full
        val six = List(6) { DiskStats("$it", 50, 100) }
        val shown = MemoryModel.of(stats.copy(disks = six)).disks
        assertEquals(listOf("0", "1", "2", "3"), shown.map { it.name })
        assertEquals(listOf("50%", "50%", "50%", "50%"), shown.map { it.value })
        assertEquals(0f, MemoryModel.of(stats.copy(disks = listOf(DiskStats("E:", 0, 0)))).disks[0].share, 0f)
    }

    private val procs = Procs(
        byCpu = List(12) { ProcEntry("cpu$it", 12.34f, 1840) },
        byMem = listOf(ProcEntry("mem", 0f, 310)),
    )

    @Test fun process_rows_come_from_the_list_of_the_sort() {
        assertEquals(10, ProcRows.of(procs, byMemory = false).size)
        assertEquals(ProcRows.Row("cpu0", "12.3%", "1.8 GB"), ProcRows.of(procs, byMemory = false)[0])
        assertEquals(listOf(ProcRows.Row("mem", "0.0%", "310 MB")), ProcRows.of(procs, byMemory = true))
        assertEquals("1.0 GB", ProcRows.of(procs.copy(byMem = listOf(ProcEntry("x", 1f, 1024))), true)[0].mem)
        assertTrue(ProcRows.of(null, byMemory = false).isEmpty())
    }

    @Test fun only_whole_process_rows_fit() {
        assertEquals(3, ProcRows.fitting(62f, 17f, 10))
        assertEquals(3, ProcRows.fitting(51f, 17f, 10))
        assertEquals(2, ProcRows.fitting(500f, 17f, 2))
        assertEquals(0, ProcRows.fitting(-5f, 17f, 10))
        assertEquals(0, ProcRows.fitting(50f, 0f, 10))
    }
}
