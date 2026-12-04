package com.sosuisha.petajournal.screen

import kotlin.math.abs
import kotlinx.coroutines.delay

/**
 * The part of a pad of four arrows that a touch at ([x], [y]) falls on. The pad is [width] wide and
 * [height] high. The lines from its corners through its middle cut it into four parts, one for each
 * arrow. `null` in the middle, a third of the pad on each side, where no arrow is meant.
 */
internal fun aim(x: Float, y: Float, width: Float, height: Float): Arrow? {
    // Measured in halves of the pad, so that the cuts go through its corners
    val across = (x - width / 2) / (width / 2)
    val down = (y - height / 2) / (height / 2)
    if (abs(across) < MIDDLE && abs(down) < MIDDLE) return null
    return if (abs(across) >= abs(down)) {
        if (across < 0) Arrow.Left else Arrow.Right
    } else {
        if (down < 0) Arrow.Up else Arrow.Down
    }
}

/** How far the middle of a pad reaches from its centre, in halves of the pad. */
private const val MIDDLE = 1f / 3

/**
 * What a touch on [arrow] does until it ends, when the coroutine is cancelled: [act] once, and
 * again and again once the touch is held.
 *
 * The hold is counted in short steps, each after the main thread had its turn. Not in one wait: the
 * main thread may stop for a while, as when Compose draws the field of another item, and a touch
 * that ended meanwhile is heard of only after the stop. One wait would be over by then, and Compose
 * would run its end before the end of the touch: the arrow would act once more (#1298).
 */
internal suspend fun hold(arrow: Arrow, act: (Arrow) -> Unit) {
    act(arrow)
    repeat(HOLD_STEPS) { delay(HOLD_STEP_MS) }
    while (true) {
        act(arrow)
        delay(REPEAT_MS)
    }
}

/** How long a touch is held before an arrow of a pad repeats: so many steps of so long. */
private const val HOLD_STEPS = 8
private const val HOLD_STEP_MS = 50L

/** How often an arrow of a pad repeats while the touch is held. */
private const val REPEAT_MS = 100L
