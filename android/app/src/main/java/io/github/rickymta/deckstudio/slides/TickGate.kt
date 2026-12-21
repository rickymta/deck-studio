package io.github.rickymta.deckstudio.slides

/** The minute ticker runs only while the view is attached AND the activity is resumed. */
class TickGate {
    private var attached = false
    private var resumed = false

    val shouldRun: Boolean get() = attached && resumed

    fun attached(v: Boolean): Boolean { attached = v; return shouldRun }
    fun resumed(v: Boolean): Boolean { resumed = v; return shouldRun }
}
