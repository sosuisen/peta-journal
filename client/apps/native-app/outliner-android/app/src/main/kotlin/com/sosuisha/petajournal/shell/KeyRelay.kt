package com.sosuisha.petajournal.shell

import com.sosuisha.petajournal.types.DeferredKey

/**
 * The keys typed while the core moves the edit to another item, and the orders of the core to put
 * the keyboard in the field of an item (ADR 087, ADR 104 decisions 2 and 3).
 *
 * While [holding] says the core holds keys, what is typed goes to the core with [hold], and not
 * into the field that still has the keyboard. An order is answered with [answer] only once the
 * field of its item took the keyboard: its keyboard connection opened, or it had one already. The
 * keys that the core gave with the order are played into the field first.
 */
class KeyRelay(
    private val holding: () -> Boolean,
    private val hold: (DeferredKey) -> Unit,
    private val answer: (UInt) -> Unit,
) {
    /** An order of the core with the number [id], for the item [itemId], and its keys. */
    private class Order(val id: UInt, val itemId: String, val keys: List<DeferredKey>)

    /** The orders not answered yet, the first first. */
    private val unanswered = mutableListOf<Order>()

    /** The item whose field has the keyboard, or `null`. */
    private var keyboardIn: String? = null

    /**
     * The user typed [text] where the field would take it. True when the core holds it: each
     * letter, and a line break as the key Enter. The field takes nothing then.
     */
    fun typed(text: CharSequence): Boolean {
        if (!holding()) return false
        text.codePoints().forEach { point ->
            hold(
                if (point == '\n'.code) named("Enter")
                else letter(String(Character.toChars(point))),
            )
        }
        return true
    }

    /** The user pressed Backspace. True when the core holds it. */
    fun backspace(): Boolean {
        if (!holding()) return false
        hold(named("Backspace"))
        return true
    }

    /** Gives [key] back to the core to hold, as if the user typed it, when the core holds keys. */
    fun give(key: DeferredKey) {
        when {
            isLetter(key) -> typed(key.key)
            key.key == "Enter" -> typed("\n")
            key.key == "Backspace" -> backspace()
        }
    }

    /**
     * The core ordered the field of [itemId] to take the keyboard, with the number [id], and gave
     * [keys] to play into it. True when that field has the keyboard already: no keyboard connection
     * opens anew, so it should call [taken] by itself. An order for no item is answered at once: no
     * field takes the keyboard for it.
     */
    fun ordered(id: UInt, itemId: String?, keys: List<DeferredKey>): Boolean {
        if (itemId == null) {
            answer(id)
            return false
        }
        unanswered += Order(id, itemId, keys)
        return keyboardIn == itemId
    }

    /** Whether the field of [itemId] has the keyboard. */
    fun hasKeyboard(itemId: String): Boolean = keyboardIn == itemId

    /**
     * The field of [itemId] took the keyboard. The keys of its orders go to [play], and then the
     * orders are answered: the core stops holding, or gives the keys held since with an order of
     * its own.
     */
    fun taken(itemId: String, play: (List<DeferredKey>) -> Unit) {
        keyboardIn = itemId
        val orders = unanswered.filter { it.itemId == itemId }
        if (orders.isEmpty()) return
        unanswered.removeAll(orders)
        val keys = orders.flatMap { it.keys }
        if (keys.isNotEmpty()) play(keys)
        for (order in orders) answer(order.id)
    }

    /**
     * The field of [itemId] lost the keyboard. An order for it that waits is answered: the field no
     * longer takes the keyboard for it, and the keys held for it are for no field.
     */
    fun lost(itemId: String) {
        if (keyboardIn == itemId) keyboardIn = null
        val orders = unanswered.filter { it.itemId == itemId }
        unanswered.removeAll(orders)
        for (order in orders) answer(order.id)
    }

    companion object {
        /** A key that the core holds as a letter: it has no code. */
        fun isLetter(key: DeferredKey): Boolean = key.code.isEmpty()

        /**
         * A key that is not a letter, by the name the core keeps it under (the `key` of a keyboard
         * event of the web).
         */
        private fun named(name: String) = DeferredKey(name, name, false, false, false, false)

        private fun letter(letter: String) = DeferredKey(letter, "", false, false, false, false)
    }
}
