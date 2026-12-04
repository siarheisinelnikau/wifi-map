package com.siarheisinelnikau.wifimap.presentation

import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/**
 * Timing of the launch scene, free of Android types so that it runs in plain JVM tests. Times are milliseconds of
 * intro time at an animator duration scale of 1; they match the Windows scene (`windows/src/splash.rs`).
 */
internal object SplashTimeline {
    /** The ground shadow of the plan fades in; the room lights are on from the first frame. */
    const val REVEAL_END = 260f
    const val FLOOR_START = 80f; const val FLOOR_END = 420f
    /** The outer walls draw as one stroke from the start, clockwise from the bottom-left corner. */
    const val PERIMETER_END = 460f
    /** The inner walls draw from the walls they meet, one after another. */
    const val PARTITION_START = 200f; const val PARTITION_STAGGER = 55f; const val PARTITION_DRAW = 240f
    /** The pin drops onto the router with a back overshoot. */
    const val PIN_START = 220f; const val PIN_END = 520f; const val PIN_VISIBLE = 140f
    /** Wi-Fi arcs spring open above the pin head, inner first. */
    const val ARC_START = 400f; const val ARC_STAGGER = 55f; const val ARC_OPEN = 360f; const val ARC_VISIBLE = 160f
    /** The router's own heat blooms as the pin lands. */
    const val ROUTER_BLOOM = 440f
    /** The survey walks through the rooms; each point pops and its heat blooms. */
    const val WALK_START = 470f; const val WALK_END = 800f; const val POINT_POP = 260f; const val BLOOM = 440f
    const val TITLE_START = 300f; const val TITLE_END = 560f
    /** The rule draws out from the centre; the signal bars rise one after another. */
    const val RULE_START = 420f; const val RULE_END = 700f
    const val BAR_START = 480f; const val BAR_STAGGER = 55f; const val BAR_RISE = 260f
    const val CAPTION_START = 500f; const val CAPTION_END = 760f
    /** One diagonal light stripe sweeps across all the steel. */
    const val GLINT_START = 380f; const val GLINT_END = 1080f
    /** The steel takes the accent: rises, holds, falls; each arc a little after the one inside it. */
    const val CHARGE_START = 740f; const val CHARGE_FULL = 860f; const val CHARGE_FADE = 940f; const val CHARGE_END = 1120f
    const val CHARGE_STAGGER = 35f
    const val PULSE_START = 760f; const val PULSE_SECOND = 880f; const val PULSE_LENGTH = 420f
    const val TEXT_FADE_START = 1210f; const val TEXT_FADE_END = 1380f
    /** The plan flies toward the viewer and fades. */
    const val EXIT_START = 1320f; const val EXIT_END = 1640f
    /** The iris opens from the pin head onto the workspace. */
    const val OPEN_START = 1380f; const val END = 1720f
    /** A tap, Back, Enter or Escape runs the ending over this time. */
    const val SKIP = 340f
    /** A moment at which nearly every part is drawn, used to warm the drawing up under the opaque backdrop. */
    const val WARM = 960f
    /** How far the workspace stands back behind the backdrop until the iris opens, as a share of its size. */
    const val CONTENT_DEPTH = .08f

    fun clamp(value: Float) = max(0f, min(1f, value))

    /** How far [value] has moved from [begin] to [end], clamped to 0..1. */
    fun span(value: Float, begin: Float, end: Float) =
        if (end <= begin) (if (value >= end) 1f else 0f) else clamp((value - begin) / (end - begin))

    fun ease(value: Float, begin: Float, end: Float) = Easing.STANDARD.at(span(value, begin, end))

    /** How strongly the steel is charged with the accent; [delay] lets the outer arcs charge later. */
    fun charge(t: Float, delay: Float = 0f): Float {
        val local = t - delay
        return ease(local, CHARGE_START, CHARGE_FULL) * (1f - ease(local, CHARGE_FADE, CHARGE_END))
    }

    /** How far the iris has opened onto the workspace, 0..1; [skipped] is the progress of a skip. */
    fun open(t: Float, skipped: Float) = Easing.STANDARD.at(max(span(t, OPEN_START, END), skipped))

    /** How far the plan has left toward the viewer, 0..1. */
    fun leave(t: Float, skipped: Float) = max(span(t, EXIT_START, EXIT_END), skipped)

    /** How far the name, the rule and the caption have faded, 0..1. */
    fun textLeave(t: Float, skipped: Float) = max(span(t, TEXT_FADE_START, TEXT_FADE_END), skipped)

    /** The workspace stands back until the iris opens and steps forward into place as it is revealed. */
    fun contentScale(t: Float, skipped: Float): Float {
        val forward = Easing.DECELERATE.at(max(span(t, OPEN_START, END), skipped))
        return 1f - CONTENT_DEPTH * (1f - forward)
    }
}

/** A cubic Bezier timing curve from (0, 0) to (1, 1), as in CSS and Android's PathInterpolator. */
internal class Easing(private val x1: Float, private val y1: Float, private val x2: Float, private val y2: Float) {
    fun at(fraction: Float): Float {
        if (fraction <= 0f) return 0f
        if (fraction >= 1f) return 1f
        var t = fraction
        for (step in 0 until 8) {
            val error = curve(t, x1, x2) - fraction
            if (abs(error) < 1e-5f) return curve(t, y1, y2)
            val slope = slope(t, x1, x2)
            if (abs(slope) < 1e-6f) break
            t = SplashTimeline.clamp(t - error / slope)
        }
        var low = 0f
        var high = 1f
        t = fraction
        for (step in 0 until 32) {
            val x = curve(t, x1, x2)
            if (abs(x - fraction) < 1e-5f) break
            if (x < fraction) low = t else high = t
            t = (low + high) / 2f
        }
        return curve(t, y1, y2)
    }

    private fun curve(t: Float, p1: Float, p2: Float): Float {
        val u = 1f - t
        return 3f * u * u * t * p1 + 3f * u * t * t * p2 + t * t * t
    }

    private fun slope(t: Float, p1: Float, p2: Float): Float {
        val u = 1f - t
        return 3f * u * u * p1 + 6f * u * t * (p2 - p1) + 3f * t * t * (1f - p2)
    }

    companion object {
        val STANDARD = Easing(.4f, 0f, .2f, 1f)
        val DECELERATE = Easing(0f, 0f, .2f, 1f)
        val ACCELERATE = Easing(.4f, 0f, 1f, 1f)
        /** Overshoots by about one percent and settles back. */
        val SPRING = Easing(.22f, 1.18f, .36f, 1f)
        /** Overshoots by about a tenth and settles back. */
        val BACK = Easing(.34f, 1.56f, .64f, 1f)
    }
}

/**
 * Turns frame times into intro time. A cold start lays out the whole workspace under the scene, so the intro waits
 * until frames arrive steadily (or [SETTLE_LIMIT_MS] has passed) and shows only the backdrop until then. A late
 * frame moves the intro on by at most two frames, so a stall shows as a short pause instead of a jump over a beat,
 * and intro time never falls more than half the plan behind the wall clock, so a slow device still finishes within
 * one and a half times the plan. A skip runs the ending on the wall clock from the moment it was asked for.
 */
internal class Playback(private val frameNanos: Long, durationScale: Float) {
    private val durationScale = max(durationScale, .01f)
    private val plannedNanos = (SplashTimeline.END * this.durationScale * 1_000_000L).toLong()
    /** One missed vsync is not visible in the intro; two in a row are. */
    private val allowedGap = 2 * frameNanos + frameNanos / 4
    private var firstFrame = -1L
    private var lastSettle = -1L
    private var steady = 0
    private var start = -1L
    private var last = -1L
    private var introNanos = 0L
    private var skipNanos = -1L

    /** Feeds one frame time; answers whether the intro plays (it has settled or been skipped). */
    fun onFrame(now: Long): Boolean {
        if (start < 0L) {
            if (firstFrame < 0L) firstFrame = now
            if (lastSettle >= 0L) steady = if (now - lastSettle <= allowedGap) steady + 1 else 0
            lastSettle = now
            if (steady >= STEADY_FRAMES || now - firstFrame >= SETTLE_LIMIT_MS * 1_000_000L * durationScale) {
                start = now
                last = now
            }
            return start >= 0L
        }
        val gap = max(0L, now - last)
        last = now
        introNanos = max(introNanos + min(gap, 2 * frameNanos), now - start - plannedNanos / 2)
        return true
    }

    val started get() = start >= 0L
    val skipping get() = skipNanos >= 0L

    /** Runs the ending from [now]; an intro that has not started starts now. */
    fun skip(now: Long) {
        if (start < 0L) {
            start = now
            last = now
        }
        if (skipNanos < 0L) skipNanos = now
    }

    /** Intro time in milliseconds at the last frame. */
    fun millis() = introNanos / 1_000_000f / durationScale

    /** How far a skip has run the ending at [now], 0..1. */
    fun skipped(now: Long) =
        if (skipNanos < 0L) 0f else SplashTimeline.clamp(max(0L, now - skipNanos) / 1_000_000f / durationScale / SplashTimeline.SKIP)

    /** Whether the workspace is being revealed: the iris opens on its own or after a skip. */
    fun ending() = skipping || millis() >= SplashTimeline.OPEN_START

    fun done(now: Long) = started && (millis() >= SplashTimeline.END || skipped(now) >= 1f)

    /** The longest the scene can stay in wall-clock milliseconds: settling, a slow pace and a skip. */
    fun limitMillis() = ((SETTLE_LIMIT_MS + SplashTimeline.END * 1.5f + SplashTimeline.SKIP) * durationScale).toLong()

    companion object {
        const val STEADY_FRAMES = 6
        const val SETTLE_LIMIT_MS = 450f
    }
}
