package io.github.rickymta.deckstudio.ui

import io.github.rickymta.deckstudio.protocol.FaceView

/** What to paint on a button; pure so every face kind is unit-testable. */
data class FacePlan(
    val drawImage: Boolean,
    val glyph: String?,
    val label: String,
    /** True when an image or glyph owns the centre and the label sits at the bottom. */
    val labelAtBottom: Boolean,
)

object FaceRenderer {
    const val GLYPH_FRACTION = 0.40f

    fun plan(face: FaceView, hasBitmap: Boolean, label: String): FacePlan {
        val image = face is FaceView.Image && hasBitmap
        val glyph = (face as? FaceView.Glyph)?.text?.takeIf { it.isNotBlank() }
        return FacePlan(image, glyph, label, labelAtBottom = image || glyph != null)
    }

    fun glyphSize(cellSide: Float): Float = cellSide * GLYPH_FRACTION
}

/** Decides when a new layout must drop the touches made on the old one. */
object LayoutChange {
    fun requiresCancel(
        old: io.github.rickymta.deckstudio.protocol.Layout?,
        new: io.github.rickymta.deckstudio.protocol.Layout,
    ): Boolean = old != null &&
        (old.pageId != new.pageId || old.buttons.map { it.id } != new.buttons.map { it.id })
}
