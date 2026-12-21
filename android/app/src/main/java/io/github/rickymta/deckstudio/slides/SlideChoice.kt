package io.github.rickymta.deckstudio.slides

/** Which slide to show after the slide list changes. Pure, so the rule is unit-tested. */
object SlideChoice {
    /**
     * [wanted] (restored or user-picked) wins when it still exists. Otherwise keep the visible
     * slide [before] unless it only came from the placeholder list shown before the agent's first
     * `slides` ([beforeIsPlaceholder]); then the first real slide is shown, not the stand-in deck.
     */
    fun pick(wanted: String?, before: String?, ids: List<String>, beforeIsPlaceholder: Boolean): String? =
        wanted?.takeIf { it in ids }
            ?: before?.takeIf { !beforeIsPlaceholder && it in ids }
            ?: ids.firstOrNull()
}
