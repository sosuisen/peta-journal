package com.sosuisha.petajournal.screen

/**
 * When the keyboard that goes down ends the edit. The heights are of the animation of the keyboard,
 * where it comes from ([moved]'s `source`) and where it goes (`target`), zero while it is down.
 */
internal class KeyboardDown {
    /**
     * Set while the keyboard is up for an edit that has not ended. The keyboard of an edit that
     * ended is still going down when the next edit starts, and must not end that one.
     */
    private var armed = false

    /** The keyboard moves, while an item is [editing] or not. True when the edit is to end. */
    fun moved(source: Int, target: Int, editing: Boolean): Boolean {
        if (target > 0) {
            armed = editing
            return false
        }
        // While the keyboard comes up, the window may tell for a moment that it is gone, with no way
        // down: that is not the user, and the keyboard comes up again (#1338)
        if (source == 0) return false
        val ends = armed && editing
        armed = false
        return ends
    }

    /** The edit ended otherwise, as by the tool: the keyboard that goes down belongs to it. */
    fun editEnded() {
        armed = false
    }
}
