package com.sosuisha.petajournal.shell

import com.sosuisha.petajournal.types.Row

/**
 * The numbers that the shell gave the bodies it told the core, the last one of each item (ADR 104,
 * decision 1). A row tells the last number that the core took for its item (`Row.told`). The field
 * of the item takes the body of the row only when that is the last number the shell gave, and no
 * word is being composed: else the field holds text that the core has not taken yet, and would lose
 * it.
 *
 * An item without a number is at 0, as a new item is. The number moves with the item when the item
 * takes a new id, and goes when the item leaves the rows, as when another page opens.
 */
class ToldBodies {
    private var last = mapOf<String, ULong>()

    /** The ids of the rows, as [follow] last saw them. */
    private var shown = listOf<String>()

    /** The last number given to a body of the item, 0 when none was. */
    fun last(itemId: String): ULong = last[itemId] ?: 0uL

    /**
     * The number of the next body of the item that the shell tells the core. It is the last number
     * from now on, before the core has taken it: the field is not written from a row of the core
     * that is behind it.
     */
    fun next(itemId: String): ULong {
        val number = last(itemId) + 1uL
        last = last + (itemId to number)
        return number
    }

    /**
     * Whether the field of the item may take the body of a row that tells [told], while the
     * keyboard does or does not compose a word in it.
     */
    fun mayOverwrite(itemId: String, told: ULong, composing: Boolean): Boolean =
        !composing && told == last(itemId)

    /** Whether the field of the item of [row] may take its body. */
    fun mayOverwrite(row: Row, composing: Boolean): Boolean =
        mayOverwrite(row.item.id, row.told, composing)

    /**
     * Follows the rows that the shell has now. The number of an item that left them goes. An item
     * that took a new id is in the place of the old one, with the number of the old one, as the
     * core moves it too: the number goes to the new id.
     */
    fun follow(rows: List<Row>) {
        val ids = rows.map { it.item.id }
        if (last.isNotEmpty()) {
            val now = ids.toSet()
            val before = shown.toSet()
            val kept = last.filterKeys { it in now }.toMutableMap()
            shown.forEachIndexed { place, id ->
                val number = last[id]
                val row = rows.getOrNull(place)
                if (id !in now && number != null && row != null) {
                    val newId = row.item.id
                    if (newId !in before && newId !in kept && row.told == number) {
                        kept[newId] = number
                    }
                }
            }
            last = kept
        }
        shown = ids
    }
}
