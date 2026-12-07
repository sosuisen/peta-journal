package com.sosuisha.petajournal.shell

import com.sosuisha.petajournal.types.DeferredKey
import com.sosuisha.petajournal.types.EditorKey
import org.junit.Assert.assertEquals
import org.junit.Test

/** The keys that the core held, played into the field that took the keyboard (ADR 104). */
class PlayedTest {
    private var holding = false
    private val log = mutableListOf<String>()
    private val relay =
        KeyRelay(holding = { holding }, hold = { log += "held ${it.key}" }, answer = {})

    private fun letter(key: String) = DeferredKey(key, "", false, false, false, false)

    private fun named(key: String) = DeferredKey(key, key, false, false, false, false)

    private fun play(keys: List<DeferredKey>, text: String, start: Int, end: Int = start) =
        play(
            keys,
            text,
            start,
            end,
            relay,
            type = { body, at -> log += "type $body $at" },
            press = { key, body, at ->
                log += "press $key $body $at"
                // The core moves the edit, and holds keys again
                holding = true
            },
        )

    // 預かった文字は、カーソルの位置に入り、コアに伝わる。
    @Test
    fun lettersGoInAtTheCursorAndTheCoreHearsOfThem() {
        val played = play(listOf(letter("x"), letter("😀")), "ab", 1)

        assertEquals(Played("ax😀b", 4), played)
        assertEquals(listOf("type ax😀b 4"), log)
    }

    // 預かった文字は、選んだ文字に置き換わる。
    @Test
    fun lettersTakeThePlaceOfTheChosenText() {
        assertEquals(Played("axd", 2), play(listOf(letter("x")), "abcd", 1, 3))
    }

    // Backspaceは、カーソルの前の1文字を消す。絵文字は1文字として数える。
    @Test
    fun backspaceDeletesTheCharacterBeforeTheCursor() {
        val played = play(listOf(named("Backspace")), "a😀b", 3)

        assertEquals(Played("ab", 1), played)
        assertEquals(listOf("type ab 1"), log)
    }

    // Enterはコアに渡り、そのあとのキーは、またコアに預けられる。
    @Test
    fun theKeysAfterEnterAreHeldAgainThroughTheCore() {
        val keys =
            listOf(letter("x"), named("Enter"), letter("y"), named("Enter"), named("Backspace"))

        val played = play(keys, "ab", 2)

        assertEquals(Played("abx", 3), played)
        assertEquals(
            listOf(
                "type abx 3",
                "press ${EditorKey.ENTER} abx 3",
                "held y",
                "held Enter",
                "held Backspace",
            ),
            log,
        )
    }

    // 先頭でのBackspaceはコアに渡り、残りのキーはコアに預けられる。
    @Test
    fun backspaceAtTheStartGoesToTheCoreAndTheRestIsHeld() {
        val played = play(listOf(named("Backspace"), letter("y")), "ab", 0)

        assertEquals(Played("ab", 0), played)
        assertEquals(listOf("press ${EditorKey.BACKSPACE} ab 0", "held y"), log)
    }

    // 使い道のないキーは、何も変えない。
    @Test
    fun aKeyOfNoUseChangesNothing() {
        assertEquals(Played("ab", 1), play(listOf(named("Tab")), "ab", 1))
        assertEquals(emptyList<String>(), log)
    }
}
