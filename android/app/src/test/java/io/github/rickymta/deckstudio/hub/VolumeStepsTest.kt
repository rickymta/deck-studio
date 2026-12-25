package io.github.rickymta.deckstudio.hub

import org.junit.Assert.assertEquals
import org.junit.Test

class VolumeStepsTest {
    private val steps = VolumeSteps(15)

    @Test fun percent_of_the_loudest() {
        assertEquals(0, steps.percent(0))
        assertEquals(60, steps.percent(9))
        assertEquals(100, steps.percent(15))
        assertEquals(100, steps.percent(99))
    }

    @Test fun buttons_stop_at_both_ends() {
        assertEquals(10, steps.moved(9, 1))
        assertEquals(8, steps.moved(9, -1))
        assertEquals(15, steps.moved(15, 1))
        assertEquals(0, steps.moved(0, -1))
    }

    @Test fun a_button_moves_at_least_a_few_percent_on_a_phone_with_many_steps() {
        assertEquals(80, VolumeSteps(150).moved(75, 1))
        assertEquals(150, VolumeSteps(150).moved(148, 1))
    }

    @Test fun a_phone_without_steps_does_not_divide_by_zero() {
        assertEquals(0, VolumeSteps(0).percent(0))
        assertEquals(0, VolumeSteps(0).moved(0, 1))
    }
}
