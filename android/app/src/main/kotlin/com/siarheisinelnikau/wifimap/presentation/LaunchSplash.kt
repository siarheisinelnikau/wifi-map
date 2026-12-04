package com.siarheisinelnikau.wifimap.presentation

import android.animation.ValueAnimator
import android.app.Activity
import android.content.Context
import android.content.pm.ApplicationInfo
import android.os.Build
import android.provider.Settings
import android.view.Choreographer
import android.view.View
import android.view.ViewTreeObserver
import android.widget.FrameLayout
import com.siarheisinelnikau.wifimap.data.Text
import com.siarheisinelnikau.wifimap.data.UserPreferences
import kotlin.math.max

/** Call from a draw or before the next invalidation so the callback belongs to that frame. */
internal fun View.afterFrameCommitted(action: () -> Unit) {
    if (Build.VERSION.SDK_INT >= 29 && isHardwareAccelerated) {
        viewTreeObserver.registerFrameCommitCallback(action)
    } else {
        post(action)
    }
}

/**
 * Plays the launch scene over the workspace and reveals the workspace through the iris. The workspace is laid out
 * under the opaque backdrop from the start and stands back (0.92) until the iris opens, then steps forward into place.
 */
internal class LaunchSplash(
    activity: Activity,
    private val parent: FrameLayout,
    private val screen: () -> View,
    prefs: UserPreferences,
    text: Text,
    private val onStart: () -> Unit,
    private val onDismiss: () -> Unit,
) {
    private val heldMillis = heldMillis(activity)
    private val scene = LaunchScene(activity, Palette.of(prefs.dark), !prefs.dark, "WifiMap", text["tagline"])
    private val firstFrame = ViewTreeObserver.OnPreDrawListener { onFirstDraw() }
    private val frameCommitted = Runnable { onFrameCommitted() }
    private val watchdog = Runnable { dismiss() }
    private val choreographer = Choreographer.getInstance()
    private val nextFrame = Choreographer.FrameCallback { animate(it) }
    private var playback: Playback? = null
    /** Whether the workspace has its focus and accessibility back; until then the scene covers it. */
    var released = false
        private set
    private var dismissed = false

    init {
        screen().importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        scene.contentDescription = text["android_splash_skip"]
        scene.onSkip = { skip() }
        scene.isFocusableInTouchMode = true
        scene.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> if (playback == null) placeContent(max(heldMillis, 0f), 0f) }
        parent.addView(scene, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT))
        if (heldMillis >= 0f) scene.show(heldMillis, 0f) else scene.viewTreeObserver.addOnPreDrawListener(firstFrame)
        if (Build.VERSION.SDK_INT >= 31) {
            activity.splashScreen.setOnExitAnimationListener { systemSplash ->
                systemSplash.remove()
                if (!dismissed && heldMillis < 0f && playback?.started != true) {
                    // Settle again once the app's own frames are on screen instead of the system splash.
                    cancelFrameCallbacks()
                    playback = null
                    scene.hold()
                    scene.viewTreeObserver.addOnPreDrawListener(firstFrame)
                }
            }
        }
        scene.requestFocus()
    }

    private fun onFirstDraw(): Boolean {
        if (scene.width == 0 || scene.height == 0 || !scene.isShown) return true
        scene.viewTreeObserver.removeOnPreDrawListener(firstFrame)
        if (Build.VERSION.SDK_INT >= 29 && scene.isHardwareAccelerated) {
            scene.viewTreeObserver.registerFrameCommitCallback(frameCommitted)
        } else {
            // A software window has no frame-commit callback. Post past this draw traversal.
            scene.post(frameCommitted)
        }
        return true
    }

    /** The backdrop is on screen: frames are counted from now and the intro starts once they are steady. */
    private fun onFrameCommitted() {
        if (dismissed) return
        val scale = durationScale(scene.context)
        if (scale <= 0f) {
            dismiss()
            return
        }
        playback = Playback(frameNanos(), scale)
        onStart()
        run()
    }

    private fun frameNanos(): Long {
        val refresh = scene.display?.refreshRate ?: 60f
        return (1_000_000_000L / (if (refresh >= 20f) refresh else 60f)).toLong()
    }

    private fun run() {
        val playback = playback ?: return
        scene.removeCallbacks(watchdog)
        scene.postDelayed(watchdog, playback.limitMillis() + WATCHDOG_SLACK_MS)
        choreographer.removeFrameCallback(nextFrame)
        choreographer.postFrameCallback(nextFrame)
    }

    private fun animate(frameTimeNanos: Long) {
        val playback = playback
        if (dismissed || playback == null) return
        if (!ValueAnimator.areAnimatorsEnabled() || !scene.isShown || scene.windowVisibility != View.VISIBLE) {
            dismiss()
            return
        }
        if (playback.onFrame(frameTimeNanos)) {
            if (playback.done(frameTimeNanos)) {
                dismiss()
                return
            }
            val t = playback.millis()
            val skipped = playback.skipped(frameTimeNanos)
            if (playback.ending()) release()
            scene.show(t, skipped)
            placeContent(t, skipped)
        } else {
            // Still settling: the backdrop covers the workspace, and the scene keeps its drawing warm under it.
            scene.invalidate()
        }
        choreographer.postFrameCallback(nextFrame)
    }

    /**
     * Runs the ending at once, as a tap, Back, Enter or Escape asks. While the ending already runs (or the scene is
     * held for a screenshot) the scene goes away at once.
     */
    fun skip() {
        if (dismissed) return
        val current = playback
        if (heldMillis >= 0f || current != null && current.started && current.ending()) {
            dismiss()
            return
        }
        val scale = durationScale(scene.context)
        if (scale <= 0f) {
            dismiss()
            return
        }
        cancelFrameCallbacks()
        val playback = current ?: Playback(frameNanos(), scale).also { this.playback = it }
        playback.skip(System.nanoTime())
        release()
        run()
    }

    /** Hands focus and accessibility back to the workspace as soon as it starts to show. */
    private fun release() {
        if (released) return
        released = true
        scene.isFocusable = false
        scene.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        screen().importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
    }

    /** Removes the scene at once. */
    fun dismiss() {
        if (dismissed) return
        dismissed = true
        cancelFrameCallbacks()
        scene.removeCallbacks(watchdog)
        screen().apply { scaleX = 1f; scaleY = 1f }
        parent.removeView(scene)
        release()
        onDismiss()
    }

    /** Scales the workspace around the pin head, where the iris opens. */
    private fun placeContent(t: Float, skipped: Float) {
        if (dismissed || scene.width == 0) return
        val content = screen()
        val scale = SplashTimeline.contentScale(t, skipped)
        content.pivotX = scene.left + scene.focusX - content.left
        content.pivotY = scene.top + scene.focusY - content.top
        content.scaleX = scale
        content.scaleY = scale
    }

    private fun cancelFrameCallbacks() {
        val observer = scene.viewTreeObserver
        observer.removeOnPreDrawListener(firstFrame)
        if (Build.VERSION.SDK_INT >= 29) observer.unregisterFrameCommitCallback(frameCommitted)
        scene.removeCallbacks(frameCommitted)
        choreographer.removeFrameCallback(nextFrame)
    }

    companion object {
        /** The extra that holds a debuggable build's scene at one point of its timeline, for screenshots. */
        const val DEBUG_PHASE = "intro_millis"
        /** Beyond the planned length the scene removes itself, so it can never stay over the workspace. */
        private const val WATCHDOG_SLACK_MS = 1_500L

        /** Whether this launch plays the scene: enabled, motion allowed and system animations on, or held for a screenshot. */
        fun shouldShow(activity: Activity, prefs: UserPreferences) = heldMillis(activity) >= 0f ||
            prefs.showSplashOnLaunch && !prefs.reducedMotion && durationScale(activity) > 0f

        private fun durationScale(context: Context): Float {
            if (!ValueAnimator.areAnimatorsEnabled()) return 0f
            if (Build.VERSION.SDK_INT >= 33) return ValueAnimator.getDurationScale()
            return Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
        }

        private fun heldMillis(activity: Activity): Float {
            val debuggable = (activity.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0
            return if (debuggable) activity.intent?.getFloatExtra(DEBUG_PHASE, -1f) ?: -1f else -1f
        }
    }
}
