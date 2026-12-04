package com.sosuisha.petajournal.shell

import com.sosuisha.petajournal.types.DeferredKey
import com.sosuisha.petajournal.types.EditorKey

/** The text of a field after the held keys were played into it, and its cursor in UTF-16 units. */
data class Played(val text: String, val cursor: Int)

/**
 * Plays the [keys] that the core held for an item into its field, which has [text] with the text
 * from [start] to [end] chosen, as if they were typed (ADR 104, decision 3). The letters go in at
 * the cursor, and Backspace deletes the character before it; the core hears of the text by [type],
 * with the cursor. Enter, and Backspace at the start, go to the core by [press], with the text and
 * the cursor: the edit moves to another item, so the keys after them are for that item, and go back
 * to [relay], which gives them to the core while it holds keys.
 */
fun play(
    keys: List<DeferredKey>,
    text: String,
    start: Int,
    end: Int,
    relay: KeyRelay,
    type: (String, Int) -> Unit,
    press: (EditorKey, String, Int) -> Unit,
): Played {
    var now = text.removeRange(start, end)
    var at = start
    var changed = start != end
    for ((index, key) in keys.withIndex()) {
        val named =
            when {
                KeyRelay.isLetter(key) -> {
                    now = now.substring(0, at) + key.key + now.substring(at)
                    at += key.key.length
                    changed = true
                    null
                }
                key.key == "Backspace" && at > 0 -> {
                    val from = now.offsetByCodePoints(at, -1)
                    now = now.removeRange(from, at)
                    at = from
                    changed = true
                    null
                }
                key.key == "Backspace" -> EditorKey.BACKSPACE
                key.key == "Enter" -> EditorKey.ENTER
                else -> null
            }
        if (named != null) {
            if (changed) type(now, at)
            press(named, now, at)
            keys.drop(index + 1).forEach { relay.give(it) }
            return Played(now, at)
        }
    }
    if (changed) type(now, at)
    return Played(now, at)
}
