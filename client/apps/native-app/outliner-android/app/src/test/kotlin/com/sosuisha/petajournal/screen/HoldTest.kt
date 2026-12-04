package com.sosuisha.petajournal.screen

import java.util.concurrent.Executors
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * What a touch on an arrow of a pad does while it is held. One thread stands for the main thread of
 * the app: like it, it runs one thing at a time, and runs what is due in the order of its time.
 */
class HoldTest {
    private val main = Executors.newSingleThreadScheduledExecutor()
    private val onMain = main.asCoroutineDispatcher()

    @After fun stop() = onMain.close()

    /** A touch on [arrow] that begins now, on the main thread. [arrows] gets what it does. */
    private fun touch(arrow: Arrow, arrows: MutableList<Arrow>): Job =
        CoroutineScope(onMain).launch { hold(arrow) { arrows += it } }

    // 押し続けたタッチは、少し待ってから、矢印を繰り返す。
    @Test
    fun a_touch_that_is_held_repeats_its_arrow() = runBlocking {
        val arrows = mutableListOf<Arrow>()
        val touch = touch(Arrow.Left, arrows)

        // A time wait on purpose: the touch is held for longer than the pad waits before it repeats
        delay(800)
        touch.cancelAndJoin()

        assertTrue("$arrows", arrows.size > 2)
        assertEquals(setOf(Arrow.Left), arrows.toSet())
    }
}
