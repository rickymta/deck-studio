package io.github.rickymta.deckstudio.plugins

import org.junit.Assert.assertEquals
import org.junit.Test

class RunningPluginsTest {
    private fun shown(p: RunningPlugins) = p.phoneAudio to p.webcam

    @Test fun anOldComputerHasSoundAndNoWebcam() = assertEquals(true to false, shown(RunningPlugins()))

    @Test fun onlyWhatRunsIsShown() {
        assertEquals(false to false, shown(RunningPlugins(emptySet())))
        assertEquals(true to false, shown(RunningPlugins(setOf("obs", "phone-audio"))))
        assertEquals(false to true, shown(RunningPlugins(setOf("webcam"))))
    }
}
