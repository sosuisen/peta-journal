package com.sosuisha.petajournal.screen

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * When the keyboard that goes down ends the edit. The heights are of the animation of the keyboard,
 * where it comes from and where it goes, as the window tells them.
 */
class KeyboardDownTest {
    private val down = KeyboardDown()

    // 上がり切ったキーボードが下がる動きで下がると、編集が終わる。
    @Test
    fun a_keyboard_that_goes_down_from_up_ends_the_edit() {
        down.moved(source = 0, target = 900, editing = true)
        down.moved(source = 900, target = 900, editing = true)

        assertTrue(down.moved(source = 900, target = 0, editing = true))
    }

    // キーボードが上がったあと、下がる動きなしに消えたと知らされても、編集は終わらない。そのあと本当に下がると、編集が終わる。
    @Test
    fun a_keyboard_said_gone_with_no_way_down_leaves_the_edit_until_it_goes_down() {
        down.moved(source = 0, target = 900, editing = true)
        down.moved(source = 900, target = 900, editing = true)

        // While the keyboard comes up, the window may tell for a moment that it is gone (#1338)
        assertFalse(down.moved(source = 0, target = 0, editing = true))
        down.moved(source = 0, target = 900, editing = true)
        down.moved(source = 900, target = 900, editing = true)
        assertTrue(down.moved(source = 900, target = 0, editing = true))
    }

    // 終わった編集のキーボードが下がる動きは、次の編集を終えない。
    @Test
    fun the_keyboard_of_an_edit_that_ended_does_not_end_the_next() {
        down.moved(source = 0, target = 900, editing = true)
        down.moved(source = 900, target = 900, editing = true)
        // The tool hides the keyboard, and the next edit starts before it has gone down
        down.editEnded()

        assertFalse(down.moved(source = 900, target = 0, editing = true))
    }

    // キーボードが上がったまま始まった編集は、キーボードが下がると終わる。
    @Test
    fun an_edit_begun_with_the_keyboard_up_ends_when_it_goes_down() {
        // The keyboard of the search comes up, and no item is edited yet
        down.searchFocused()
        down.moved(source = 0, target = 900, editing = false)
        down.moved(source = 900, target = 900, editing = false)
        // An item is touched: the keyboard stays up, and does not move
        down.editStarted()

        assertTrue(down.moved(source = 900, target = 0, editing = true))
    }

    // 道具で終えた編集のキーボードが下がり始める前に次の編集が始まっても、そのキーボードは次の編集を終えない。
    @Test
    fun the_keyboard_of_an_edit_that_ended_does_not_end_the_next_that_started_before_it_moved() {
        down.moved(source = 0, target = 900, editing = true)
        down.moved(source = 900, target = 900, editing = true)
        // The tool hides the keyboard, and the next edit starts before the keyboard has moved
        down.editEnded()
        down.editStarted()

        assertFalse(down.moved(source = 900, target = 0, editing = true))
    }
}
