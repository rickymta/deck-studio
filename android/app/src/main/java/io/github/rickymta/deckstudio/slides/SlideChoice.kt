package io.github.rickymta.deckstudio.slides

import io.github.rickymta.deckstudio.panel.PanelModel

/** Which slide to show after the slide list changes. Pure, so the rule is unit-tested. */
object SlideChoice {
    /**
     * [wanted] (restored or user-picked) wins when it still exists. Otherwise keep the visible
     * slide [before] unless it only came from the placeholder list shown before the agent's first
     * `panel` ([beforeIsPlaceholder]); then the first real page is shown, not the stand-in.
     */
    fun pick(wanted: String?, before: String?, ids: List<String>, beforeIsPlaceholder: Boolean): String? =
        if (ids.isEmpty()) null else PanelModel.pick(wanted, before.takeUnless { beforeIsPlaceholder }, ids)
}
