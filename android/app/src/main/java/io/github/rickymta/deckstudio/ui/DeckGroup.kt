package io.github.rickymta.deckstudio.ui

import io.github.rickymta.deckstudio.protocol.Layout
import io.github.rickymta.deckstudio.protocol.State

/** What the activity and the pager need from one button grid. */
interface DeckHandle {
    fun setLayout(m: Layout)
    fun applyState(m: State)

    /** A touch became a swipe: `cancel` for every held non-hold button. */
    fun cancelForSwipe()
    fun cancelAll()

    /** True while a held button or a slider drag must block swiping. */
    fun holdingBlocksSwipe(): Boolean
}

/**
 * Every live button grid. Only the one on the visible page can be touched, but all of them get the
 * same layout, state and cancels, so none can be left with a stuck press. Main thread only.
 */
class DeckGroup<D : DeckHandle> {
    private val decks = ArrayList<D>()

    /** The agent's layout with later states merged in: a grid created afterwards starts from it. */
    private var layout: Layout? = null

    val members: List<D> get() = decks

    fun add(deck: D) {
        decks += deck
        layout?.let(deck::setLayout)
    }

    fun setLayout(m: Layout) {
        layout = m
        decks.forEach { it.setLayout(m) }
    }

    fun applyState(m: State) {
        layout = layout?.let { l -> StateMerge.apply(l, m) { true } }
        decks.forEach { it.applyState(m) }
    }

    fun cancelForSwipe() = decks.forEach { it.cancelForSwipe() }

    fun cancelAll() = decks.forEach { it.cancelAll() }

    fun holdingBlocksSwipe(): Boolean = decks.any { it.holdingBlocksSwipe() }

    /**
     * The grids are about to be removed. Held taps are cancelled first ([cancelAll] alone would
     * release them, which runs their action); holds are then released.
     */
    fun retire() {
        cancelForSwipe()
        cancelAll()
        decks.clear()
    }
}
