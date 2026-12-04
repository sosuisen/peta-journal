package com.sosuisha.petajournal.screen

import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit.MILLISECONDS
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

    // 押してすぐ離したタッチは、矢印を1回だけ行う。項目をまたいだ直後のように、メインスレッドが止まっていて、離したことが遅れて届いても、2回目は行わない（#1298）。
    @Test
    fun a_touch_that_ends_while_the_main_thread_is_stopped_acts_once() = runBlocking {
        val arrows = mutableListOf<Arrow>()
        val touch = touch(Arrow.Right, arrows)

        // The touch ends a moment after it began, while the main thread is stopped for longer than
        // a touch is held before its arrow repeats. The end is heard of after the stop
        // A time wait on purpose: the test is about the time the pad counts while the thread stops
        main.schedule({ touch.cancel() }, 500, MILLISECONDS)
        // A time wait on purpose: it is the stop of the main thread
        main.execute { Thread.sleep(600) }
        touch.join()

        assertEquals(listOf(Arrow.Right), arrows)
    }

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
