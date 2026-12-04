package com.sosuisha.petajournal.screen

import android.os.Handler
import android.os.Looper
import androidx.compose.ui.platform.AndroidUiDispatcher
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

/**
 * What a touch on an arrow of a pad does, on the main thread of a device, with the dispatcher that
 * Compose runs the pad and the drawing of the screen on. The tests of the screen cannot show it:
 * their rule runs the screen on a dispatcher of their own, with a clock of their own.
 */
@RunWith(AndroidJUnit4::class)
class HoldOnMainThreadTest {
    // 押してすぐ離したタッチは、矢印を1回だけ行う。Compose が画面を描き直す間にメインスレッドが止まり、離したことが遅れて届いても、2回目は行わない（#1298）。
    @Test
    fun a_touch_that_ends_while_compose_stops_the_main_thread_acts_once() {
        val arrows = CopyOnWriteArrayList<Arrow>()
        val ui = AndroidUiDispatcher.Main
        lateinit var touch: Job
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            touch = CoroutineScope(ui).launch { hold(Arrow.Right) { arrows += it } }
            // The touch ends a moment after it began, and the end comes through the looper of the
            // main thread, as a touch does. It is heard of only after the stop
            // A time wait on purpose: the test is about the time the pad counts while the thread
            // stops
            Handler(Looper.getMainLooper()).postDelayed({ touch.cancel() }, 500)
            // The stop is where Compose draws the screen again, in its dispatcher, for longer than
            // a touch is held before its arrow repeats
            // A time wait on purpose: it is the stop of the main thread
            CoroutineScope(ui).launch { Thread.sleep(600) }
        }

        runBlocking { withTimeout(WAIT_MS) { touch.join() } }

        assertEquals(listOf(Arrow.Right), arrows)
    }
}
