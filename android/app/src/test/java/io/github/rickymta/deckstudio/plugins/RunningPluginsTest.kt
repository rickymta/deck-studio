package io.github.rickymta.deckstudio.plugins

import org.junit.Assert.assertEquals
import org.junit.Test

class RunningPluginsTest {
    private fun shown(p: RunningPlugins) = Triple(p.phoneAudio, p.webcam, p.microphone)

    @Test fun anOldComputerOnlyHasSound() = assertEquals(Triple(true, false, false), shown(RunningPlugins()))

    @Test fun onlyWhatRunsIsShown() {
        assertEquals(Triple(false, false, false), shown(RunningPlugins(emptySet())))
        assertEquals(Triple(true, false, false), shown(RunningPlugins(setOf("obs", "phone-audio"))))
        assertEquals(Triple(false, true, false), shown(RunningPlugins(setOf("webcam"))))
        assertEquals(Triple(false, false, true), shown(RunningPlugins(setOf("microphone"))))
    }
}
