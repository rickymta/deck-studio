package io.github.rickymta.deckstudio.hub

import io.github.rickymta.deckstudio.plugins.RunningPlugins
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class HubStateTest {
    private val all = RunningPlugins(setOf("phone-audio", "webcam", "microphone"))

    @Test fun the_sound_is_always_there_for_the_volume() {
        assertEquals(listOf(Tool.SOUND), HubState(RunningPlugins(emptySet())).tools)
    }

    @Test fun camera_and_microphone_come_with_their_plugins() {
        assertEquals(listOf(Tool.SOUND, Tool.CAMERA, Tool.MICROPHONE), HubState(all).tools)
        assertEquals(listOf(Tool.SOUND, Tool.MICROPHONE), HubState(RunningPlugins(setOf("microphone"))).tools)
    }

    @Test fun what_is_on_can_be_turned_off_without_its_plugin() {
        assertEquals(listOf(Tool.SOUND, Tool.CAMERA), HubState(RunningPlugins(emptySet()), on = setOf(Tool.CAMERA)).tools)
    }

    @Test fun shows_what_is_on_in_a_fixed_order() {
        val s = HubState(all, on = linkedSetOf(Tool.MICROPHONE, Tool.SOUND))
        assertEquals(listOf(Tool.SOUND, Tool.MICROPHONE), s.active)
    }

    @Test fun never_fades_while_the_camera_or_the_microphone_is_on() {
        assertFalse(HubState(all, on = setOf(Tool.SOUND)).capturing)
        assertTrue(HubState(all, on = setOf(Tool.CAMERA)).capturing)
        assertTrue(HubState(all, on = setOf(Tool.MICROPHONE)).capturing)
    }

    @Test fun opens_on_what_captures_then_on_the_last_choice() {
        assertEquals(Tool.MICROPHONE, HubState(all, on = setOf(Tool.SOUND, Tool.MICROPHONE)).first(Tool.SOUND))
        assertEquals(Tool.CAMERA, HubState(all, on = setOf(Tool.CAMERA, Tool.MICROPHONE)).first(Tool.SOUND))
        assertEquals(Tool.MICROPHONE, HubState(all, on = setOf(Tool.CAMERA, Tool.MICROPHONE)).first(Tool.MICROPHONE))
        assertEquals(Tool.CAMERA, HubState(all).first(Tool.CAMERA))
        assertEquals(Tool.SOUND, HubState(RunningPlugins(emptySet())).first(Tool.CAMERA))
    }
}
