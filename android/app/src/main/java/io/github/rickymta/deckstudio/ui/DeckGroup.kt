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
 * Every live button grid. Each belongs to a root, the deck page its slide starts on ("" is the home
 * page), and gets only the layouts for that root. Only the grid on the visible page can be touched,
 * but all of them get every state and cancel, so none can be left with a stuck press. Main thread only.
 */
class DeckGroup<D : DeckHandle> {
    private val decks = ArrayList<D>()
    private val roots = HashMap<D, String>()

    /** The last layout of each root with later states merged in: a grid created afterwards starts from it. */
    private val layouts = HashMap<String, Layout>()

    val members: List<D> get() = decks

    fun add(deck: D, root: String = "") {
        decks += deck
        roots[deck] = root
        layouts[root]?.let(deck::setLayout)
    }

    fun setLayout(m: Layout) {
        val root = m.root.orEmpty()
        layouts[root] = m
        decks.forEach { if (roots[it] == root) it.setLayout(m) }
    }

    /** Button ids are unique in the whole deck, so a state changes only the grids that show its buttons. */
    fun applyState(m: State) {
        for (entry in layouts) entry.setValue(StateMerge.apply(entry.value, m) { true })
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
        roots.clear()
    }
}
