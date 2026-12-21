package io.github.rickymta.deckstudio.ui

import io.github.rickymta.deckstudio.protocol.FaceView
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
}
