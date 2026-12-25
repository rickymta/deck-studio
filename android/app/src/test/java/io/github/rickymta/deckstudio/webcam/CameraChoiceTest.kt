package io.github.rickymta.deckstudio.webcam

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class CameraChoiceTest {
    private fun size(vararg all: Pair<Int, Int>) =
        CameraChoice.size(all.map { PictureSize(it.first, it.second) }, 1280, 720)?.let { it.width to it.height }

    @Test fun theExactSizeWins() =
        assertEquals(1280 to 720, size(1920 to 1080, 1280 to 960, 1280 to 720, 720 to 1280))

    @Test fun otherwiseTheNearestOfTheSameShape() {
        assertEquals(960 to 540, size(1280 to 960, 960 to 540, 1920 to 1080, 640 to 480))
        assertEquals(1920 to 1080, size(1280 to 960, 1920 to 1080, 640 to 480))
    }

    @Test fun anOldCameraWithoutWideSizes() {
        assertEquals(1024 to 768, size(640 to 480, 1024 to 768, 320 to 240, 176 to 144))
        assertNull(size())
        assertNull(size(480 to 640))
    }

    @Test fun picksTheSteadiestRangeAtTheSpeed() {
        assertEquals(30..30, CameraChoice.fps(listOf(15..15, 15..30, 30..30, 30..60), 30))
        assertEquals(15..15, CameraChoice.fps(listOf(15..15, 15..30, 30..30), 15))
        assertEquals(7..30, CameraChoice.fps(listOf(7..15, 7..30), 60))
        assertNull(CameraChoice.fps(emptyList(), 30))
    }

    @Test fun oldPhonesCountInThousandths() {
        val r = CameraChoice.fps(listOf(15000..15000, 7000..30000, 24000..30000), 30)!!
        assertEquals(24000..30000, r)
        assertEquals(30, CameraChoice.perSecond(r))
        assertEquals(30, CameraChoice.perSecond(15..30))
    }

    @Test fun whichWayIsUp() {
        // The usual phone: the back sensor sits at 90, the front one at 270.
        fun back(held: Int) = CameraChoice.rotation(90, held, Facing.BACK)
        fun front(held: Int) = CameraChoice.rotation(270, held, Facing.FRONT)
        assertEquals(listOf(90, 180, 270, 0), listOf(0, 90, 180, 270).map(::back))
        assertEquals(listOf(270, 180, 90, 0), listOf(0, 90, 180, 270).map(::front))
    }

    @Test fun theHeldAngleSticksUntilWellPastTheDiagonal() {
        assertEquals(0, CameraChoice.held(0, 59))
        assertEquals(90, CameraChoice.held(0, 61))
        assertEquals(90, CameraChoice.held(90, 31))
        assertEquals(0, CameraChoice.held(90, 29))
        assertEquals(0, CameraChoice.held(0, 301))
        assertEquals(270, CameraChoice.held(0, 299))
        assertEquals(0, CameraChoice.held(270, 340))
        assertEquals(180, CameraChoice.held(0, 180))
        assertEquals(270, CameraChoice.held(270, -1)) // flat on the table
    }

    private val hd = CameraSettings(1280, 720, 30, 4_000_000, Facing.BACK)

    @Test fun aSwitchOnThePhoneSurvivesOtherSettings() {
        val wanted = WantedCamera()
        assertNull(wanted.flip())
        assertEquals(hd, wanted.fromComputer(hd))
        assertEquals(Facing.FRONT, wanted.flip()!!.facing)
        val slower = wanted.fromComputer(hd.copy(fps = 15))
        assertEquals(hd.copy(fps = 15, facing = Facing.FRONT), slower)
        assertEquals(slower, wanted.current)
    }

    @Test fun theComputerCanSwitchToo() {
        val wanted = WantedCamera()
        wanted.fromComputer(hd)
        wanted.flip()
        wanted.flip()
        assertEquals(Facing.FRONT, wanted.fromComputer(hd.copy(facing = Facing.FRONT)).facing)
        assertEquals(Facing.BACK, wanted.fromComputer(hd).facing)
    }
}
