package com.sosuisha.petajournal.screen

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
}
