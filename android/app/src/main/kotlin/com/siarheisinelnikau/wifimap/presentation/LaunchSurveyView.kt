package com.siarheisinelnikau.wifimap.presentation

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import android.os.Build
import android.os.SystemClock
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import com.siarheisinelnikau.wifimap.data.Text
import com.siarheisinelnikau.wifimap.data.UserPreferences
import kotlin.math.min
import kotlin.math.sqrt

private const val DURATION_MS = 1920f
private const val HANDOFF = 0.82f
private val INK = Color.rgb(16, 27, 39)
private val PAPER = Color.rgb(240, 246, 254)
private val BLUE = Color.rgb(148, 212, 243)
private val AMBER = Color.rgb(242, 195, 142)

private data class Waypoint(val x: Float, val y: Float, val time: Float)
private val route = listOf(
    Waypoint(0.430f, 0.850f, 0.12f),
    Waypoint(0.357f, 0.560f, 0.27f),
    Waypoint(0.395f, 0.469f, 0.34f),
    Waypoint(0.552f, 0.469f, 0.41f),
    Waypoint(0.552f, 0.314f, 0.49f),
    Waypoint(0.552f, 0.470f, 0.56f),
    Waypoint(0.747f, 0.470f, 0.66f),
    Waypoint(0.756f, 0.728f, 0.75f),
    Waypoint(0.872f, 0.743f, 0.80f),
)

private data class SurveyArea(val bounds: RectF, val time: Float, val tint: Int)
private val areas = listOf(
    SurveyArea(RectF(0.052f, 0.538f, 0.474f, 0.941f), 0.12f, Color.rgb(247, 185, 113)),
    SurveyArea(RectF(0.266f, 0.060f, 0.624f, 0.386f), 0.39f, Color.rgb(111, 209, 195)),
    SurveyArea(RectF(0.716f, 0.376f, 0.949f, 0.803f), 0.60f, Color.rgb(140, 191, 246)),
)

private fun smooth(value: Float): Float {
    val t = value.coerceIn(0f, 1f)
    return t * t * (3f - 2f * t)
}

private fun Int.opacity(value: Float) = (this and 0xffffff) or ((255f * value).toInt() shl 24)

/** Call from a draw or before the next invalidation so the callback belongs to that frame. */
internal fun View.afterFrameCommitted(action: () -> Unit) {
    if (Build.VERSION.SDK_INT >= 29 && isHardwareAccelerated) {
        viewTreeObserver.registerFrameCommitCallback(action)
    } else {
        post(action)
    }
}

internal class LaunchSurveyView private constructor(
    context: Context,
    private val art: Bitmap,
    private val colors: Palette,
    private val tagline: String,
    private val skipLabel: String,
    private val firstFrame: () -> Unit,
    private val finish: () -> Unit,
) : View(context) {
    private val brush = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
    private val plan = RectF()
    private val medium = Typeface.create("sans-serif-medium", Typeface.NORMAL)
    private var armed = false
    private var waitingForFrame = false
    private var start: Long? = null
    private var finishing = false

    init {
        isClickable = true
        isFocusableInTouchMode = true
        contentDescription = skipLabel
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        requestFocus()
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean = when (keyCode) {
        KeyEvent.KEYCODE_ESCAPE, KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_SPACE -> performClick()
        else -> super.onKeyDown(keyCode, event)
    }

    fun begin() {
        if (armed || !isAttachedToWindow) return
        armed = true
        invalidate()
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) performClick()
        return true
    }

    override fun performClick(): Boolean {
        super.performClick()
        finish()
        return true
    }

    override fun onDraw(canvas: Canvas) {
        if (armed && !waitingForFrame) {
            waitingForFrame = true
            afterFrameCommitted {
                if (isAttachedToWindow) {
                    start = SystemClock.uptimeMillis()
                    firstFrame()
                    postInvalidateOnAnimation()
                }
            }
        }
        val t = start?.let { ((SystemClock.uptimeMillis() - it) / DURATION_MS).coerceIn(0f, 1f) } ?: 0f
        if (t >= 1f) {
            if (!finishing) {
                finishing = true
                post(finish)
            }
            return
        }
        if (start != null) postInvalidateOnAnimation()
        val wipe = smooth((t - HANDOFF) / (1f - HANDOFF))
        canvas.save()
        canvas.clipRect(width * wipe, 0f, width.toFloat(), height.toFloat())
        canvas.drawColor(colors.background)

        val portrait = height >= width
        val enter = smooth(t / 0.43f)
        val w = min(width * (if (portrait) 0.94f else 0.65f), height * 1.15f) * (0.925f + 0.075f * enter)
        val h = w * art.height / art.width
        val centerX = width * (if (portrait) 0.5f else 0.64f) + w * (0.035f * (1f - enter) + 0.09f * wipe)
        val centerY = height * (if (portrait) 0.49f else 0.51f)
        plan.set(centerX - w / 2f, centerY - h / 2f, centerX + w / 2f, centerY + h / 2f)
        val scale = w / 550f

        brush.alpha = 150
        canvas.drawBitmap(art, null, plan, brush)
        for (area in areas) {
            val reveal = smooth((t - area.time) / 0.17f)
            if (reveal == 0f) continue
            val bounds = area.bounds
            val front = x(bounds.left + (bounds.right - bounds.left) * reveal)
            val top = y(bounds.top)
            val bottom = y(bounds.bottom)
            canvas.save()
            canvas.clipRect(x(bounds.left), top, front, bottom)
            brush.alpha = 226
            canvas.drawBitmap(art, null, plan, brush)
            fill(area.tint.opacity(0.27f))
            canvas.drawRect(x(bounds.left), top, front, bottom, brush)
            canvas.restore()
            stroke(area.tint.opacity((1f - reveal) * 0.85f), 2.4f * scale)
            canvas.drawLine(front, top, front, bottom, brush)
        }

        canvas.save()
        canvas.clipRect(plan)
        val routerX = x(route[0].x)
        val routerY = y(route[0].y)
        for (index in 0..2) {
            val wave = (t + 0.025f - index * 0.13f) / 0.56f
            if (wave <= 0f || wave >= 1f) continue
            val radius = w * (0.055f + 0.64f * wave)
            val strength = smooth(wave * 11f) * sqrt(1f - wave)
            stroke(BLUE.opacity(0.20f * strength), 10f * scale)
            canvas.drawCircle(routerX, routerY, radius, brush)
            stroke(BLUE.opacity(strength), 3.5f * scale)
            canvas.drawCircle(routerX, routerY, radius, brush)
        }

        var probeX = routerX
        var probeY = routerY
        for (index in 0 until route.lastIndex) {
            val a = route[index]
            val b = route[index + 1]
            if (t < a.time) break
            val progress = smooth((t - a.time) / (b.time - a.time))
            probeX = x(a.x + (b.x - a.x) * progress)
            probeY = y(a.y + (b.y - a.y) * progress)
            stroke(INK.opacity(0.78f), 9f * scale)
            canvas.drawLine(x(a.x), y(a.y), probeX, probeY, brush)
            stroke(PAPER, 3.6f * scale)
            canvas.drawLine(x(a.x), y(a.y), probeX, probeY, brush)
        }
        for (index in stops) {
            val (px, py, time) = route[index]
            if (index != 0 && t < time) continue
            pin(canvas, x(px), y(py), scale, AMBER)
            fill(AMBER)
            canvas.drawCircle(x(px), y(py), 3.7f * scale, brush)
        }
        fill(BLUE.opacity(0.34f))
        canvas.drawCircle(probeX, probeY, 20f * scale, brush)
        pin(canvas, probeX, probeY, scale, PAPER)
        canvas.restore()

        val density = resources.displayMetrics.density
        val titleSize = min(width * (if (portrait) 0.12f else 0.065f), 52f * density)
        val labelSize = min(width * (if (portrait) 0.043f else 0.023f), 17f * density)
        val left = width * (if (portrait) 0.078f else 0.046f)
        val titleY = if (portrait) min(height * 0.28f, plan.top - 52f * density) else height * 0.48f
        text(canvas, "WifiMap", left, titleY, titleSize, colors.text, medium)
        text(canvas, tagline, left, titleY + labelSize * 2f, labelSize, colors.accent)
        brush.textAlign = Paint.Align.RIGHT
        text(canvas, skipLabel, width - left, height * 0.86f, labelSize, colors.muted)
        brush.textAlign = Paint.Align.LEFT

        if (wipe > 0f) {
            stroke(BLUE, 2f * density)
            canvas.drawLine(width * wipe, 0f, width * wipe, height.toFloat(), brush)
        }
        canvas.restore()
    }

    private fun x(fraction: Float) = plan.left + plan.width() * fraction
    private fun y(fraction: Float) = plan.top + plan.height() * fraction

    private fun fill(color: Int) {
        brush.style = Paint.Style.FILL
        brush.color = color
    }

    private fun stroke(color: Int, width: Float) {
        brush.style = Paint.Style.STROKE
        brush.color = color
        brush.strokeWidth = width
        brush.strokeCap = Paint.Cap.ROUND
    }

    private fun pin(canvas: Canvas, x: Float, y: Float, scale: Float, color: Int) {
        fill(INK)
        canvas.drawCircle(x, y, 8.5f * scale, brush)
        stroke(color, 2.9f * scale)
        canvas.drawCircle(x, y, 8.5f * scale, brush)
    }

    private fun text(
        canvas: Canvas, label: String, x: Float, y: Float, size: Float, color: Int,
        typeface: Typeface = Typeface.DEFAULT,
    ) {
        fill(color)
        brush.typeface = typeface
        brush.textSize = size
        canvas.drawText(label, x, y, brush)
    }

    companion object {
        private val stops = intArrayOf(0, 1, 4, 8)

        fun create(
            context: Context, prefs: UserPreferences, text: Text,
            firstFrame: () -> Unit, finish: () -> Unit,
        ): LaunchSurveyView? {
            if (!prefs.showSplashOnLaunch || prefs.reducedMotion || !ValueAnimator.areAnimatorsEnabled()) return null
            val art = try {
                context.assets.open("survey-plan.jpg").use { BitmapFactory.decodeStream(it) }
            } catch (_: java.io.IOException) {
                null
            } ?: return null
            return LaunchSurveyView(context, art, Palette.of(prefs.dark), text["tagline"], text["android_splash_skip"], firstFrame, finish)
        }
    }
}
