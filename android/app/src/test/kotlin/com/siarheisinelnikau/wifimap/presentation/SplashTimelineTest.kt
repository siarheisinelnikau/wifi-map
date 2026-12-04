package com.siarheisinelnikau.wifimap.presentation

import com.siarheisinelnikau.wifimap.presentation.SplashTimeline as T
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SplashTimelineTest {
    private val frame = 16_666_667L

    /** Feeds steady frames until the intro starts and answers the time of the first intro frame. */
    private fun settle(playback: Playback, from: Long = 0L): Long {
        var now = from
        while (!playback.onFrame(now)) now += frame
        return now
    }

    @Test fun workspaceStaysHiddenUntilTheIrisOpens() {
        for (t in listOf(0f, 16f, 240f, 800f, T.TEXT_FADE_START, T.OPEN_START - 1f)) {
            assertEquals(0f, T.open(t, 0f), 0f)
            assertEquals(1f - T.CONTENT_DEPTH, T.contentScale(t, 0f), 1e-6f)
        }
        assertEquals(1f, T.open(T.END, 0f), 0f)
        assertEquals(1f, T.contentScale(T.END, 0f), 1e-6f)
        val playback = Playback(frame, 1f)
        assertFalse(playback.onFrame(0L))
        assertFalse(playback.started)
        assertFalse(playback.ending())
    }

    @Test fun steadyFramesPlayTheTimelineOnTheWallClock() {
        val playback = Playback(frame, 1f)
        val start = settle(playback)
        var now = start
        while (!playback.done(now)) {
            now += frame
            playback.onFrame(now)
        }
        assertEquals(T.END, (now - start) / 1_000_000f, 17f)
    }

    @Test fun aLateFrameDoesNotJumpOrStretchTheIntro() {
        val playback = Playback(frame, 1f)
        var now = settle(playback)
        val start = now
        repeat(20) { now += frame; playback.onFrame(now) }
        val before = playback.millis()
        // A stall: the next frame comes 600 ms late and moves the intro on by at most two frames.
        now += 600_000_000L
        playback.onFrame(now)
        assertTrue(playback.millis() - before <= 2 * frame / 1_000_000f + .01f)
        while (!playback.done(now)) {
            now += frame
            playback.onFrame(now)
        }
        assertTrue((now - start) / 1_000_000f <= T.END * 1.5f + 17f)
    }

    @Test fun skipRunsTheEnding() {
        val playback = Playback(frame, 1f)
        var now = settle(playback)
        repeat(18) { now += frame; playback.onFrame(now) }
        playback.skip(now)
        assertTrue(playback.ending())
        assertFalse(playback.done(now))
        val skippedAt = now
        while (!playback.done(now)) {
            now += frame
            playback.onFrame(now)
        }
        assertEquals(T.SKIP, (now - skippedAt) / 1_000_000f, 17f)
        assertEquals(1f, T.open(playback.millis(), playback.skipped(now)), 0f)
        assertEquals(1f, T.leave(playback.millis(), playback.skipped(now)), 0f)
    }

    @Test fun aSkipBeforeTheFramesSettleStartsTheEndingAtOnce() {
        val playback = Playback(frame, 1f)
        assertFalse(playback.onFrame(0L))
        playback.skip(frame)
        assertTrue(playback.started)
        assertTrue(playback.done(frame + (T.SKIP * 1_000_000L).toLong()))
    }

    @Test fun curvesRunFromZeroToOneAndTheBouncyOnesOvershoot() {
        for (curve in listOf(Easing.STANDARD, Easing.DECELERATE, Easing.ACCELERATE, Easing.SPRING, Easing.BACK)) {
            assertEquals(0f, curve.at(0f), 0f)
            assertEquals(1f, curve.at(1f), 0f)
        }
        assertTrue((1..99).any { Easing.BACK.at(it / 100f) > 1.05f })
        assertTrue((1..99).any { Easing.SPRING.at(it / 100f) > 1f })
        assertEquals(0f, T.charge(T.CHARGE_START), 0f)
        assertEquals(1f, T.charge(T.CHARGE_FULL), 1e-4f)
        assertEquals(0f, T.charge(T.CHARGE_END), 1e-6f)
    }
}
