package io.github.rickymta.deckstudio.ui

import io.github.rickymta.deckstudio.protocol.ButtonView
import io.github.rickymta.deckstudio.protocol.ButtonState
import io.github.rickymta.deckstudio.protocol.FaceView
import io.github.rickymta.deckstudio.protocol.Layout
import io.github.rickymta.deckstudio.protocol.State
import org.junit.Assert.assertEquals
import org.junit.Test

class FaceRendererTest {
    @Test fun noneShowsCenteredLabel() {
        val p = FaceRenderer.plan(FaceView.None, false, "Copy")
        assertEquals(FacePlan(drawImage = false, glyph = null, label = "Copy", labelAtBottom = false), p)
    }

    @Test fun imageWithBitmapDrawsImageAndBottomLabel() {
        val p = FaceRenderer.plan(FaceView.Image("0123456789abcdef"), true, "Mic")
        assertEquals(FacePlan(drawImage = true, glyph = null, label = "Mic", labelAtBottom = true), p)
    }

    @Test fun imageNotYetLoadedFallsBackToCenteredLabel() {
        val p = FaceRenderer.plan(FaceView.Image("0123456789abcdef"), false, "Mic")
        assertEquals(FacePlan(drawImage = false, glyph = null, label = "Mic", labelAtBottom = false), p)
    }

    @Test fun glyphDrawsGlyphAndBottomLabel() {
        val p = FaceRenderer.plan(FaceView.Glyph("\u29C9"), false, "Copy")
        assertEquals(FacePlan(drawImage = false, glyph = "\u29C9", label = "Copy", labelAtBottom = true), p)
    }

    @Test fun glyphWithoutLabel() {
        val p = FaceRenderer.plan(FaceView.Glyph("A"), false, "")
        assertEquals(FacePlan(drawImage = false, glyph = "A", label = "", labelAtBottom = true), p)
    }

    @Test fun blankGlyphIsTreatedAsNone() {
        val p = FaceRenderer.plan(FaceView.Glyph(" "), false, "X")
        assertEquals(FacePlan(drawImage = false, glyph = null, label = "X", labelAtBottom = false), p)
    }

    @Test fun glyphSizeIsFortyPercentOfCell() {
        assertEquals(40f, FaceRenderer.glyphSize(100f), 0.001f)
    }

    private fun layout() = Layout(
        "p", 1, 3,
        listOf(
            ButtonView("rec", 0, "Rec", bg = "#1F2937", fg = "#fff"),
            ButtonView("vol", 1, "Vol", bg = "#1F2937", fg = "#fff", mode = "slider", level = 50),
            ButtonView("mic", 2, "Mic", bg = "#1F2937", fg = "#fff"),
        ),
    )

    @Test fun onFaceShowsStateGlyphBgAndLabel() {
        val out = StateMerge.apply(
            layout(),
            State(listOf(ButtonState("rec", on = true, unavailable = false, face = FaceView.Glyph("\u25CF"), bg = "#B91C1C", label = "Recording"))),
        ) { true }
        val b = out.buttons[0]
        assertEquals(true, b.on)
        assertEquals("#B91C1C", b.bg)
        val p = FaceRenderer.plan(b.face, false, b.label)
        assertEquals(FacePlan(drawImage = false, glyph = "\u25CF", label = "Recording", labelAtBottom = true), p)
    }

    @Test fun stateMessageUpdatesOnlyMatchingIds() {
        val l = layout()
        val out = StateMerge.apply(
            l,
            State(listOf(
                ButtonState("ghost", on = true, unavailable = true),
                ButtonState("mic", on = false, unavailable = true),
                ButtonState("vol", on = false, unavailable = false, level = 35),
            )),
        ) { true }
        assertEquals(l.buttons[0], out.buttons[0])            // untouched
        assertEquals(true, out.buttons[2].unavailable)
        assertEquals("Mic", out.buttons[2].label)
        assertEquals(35, out.buttons[1].level)
        assertEquals(3, out.buttons.size)
    }

    @Test fun absentFieldsKeepCurrentValuesAndRemoteLevelCanBeRejected() {
        val l = layout()
        val out = StateMerge.apply(
            l, State(listOf(ButtonState("vol", on = true, unavailable = false, level = 10))),
        ) { id -> id != "vol" }
        val v = out.buttons[1]
        assertEquals(50, v.level)       // rejected: the finger owns the value
        assertEquals(true, v.on)        // other fields still apply
        assertEquals("Vol", v.label)
        assertEquals("#1F2937", v.bg)
    }

    @Test fun levelTextIsPercent() {
        assertEquals("35%", FaceRenderer.levelText(35))
    }
}
