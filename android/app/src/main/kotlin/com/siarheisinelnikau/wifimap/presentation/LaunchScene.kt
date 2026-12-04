package com.siarheisinelnikau.wifimap.presentation

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.RadialGradient
import android.graphics.Shader
import android.graphics.Typeface
import android.os.Build
import android.text.TextPaint
import android.text.TextUtils
import android.util.TypedValue
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.WindowInsets
import com.siarheisinelnikau.wifimap.presentation.PlanGeometry as G
import com.siarheisinelnikau.wifimap.presentation.SplashTimeline as T
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

/** The corner lights of the family. */
private const val COOL_LIGHT = 0xFFB5CFFF.toInt()
private const val WARM_LIGHT = 0xFFE1C992.toInt()
/** The plan grows by this share as it flies toward the viewer. */
private const val FLIGHT = .32f
/** The share of the iris that is clear; the rest is its soft edge. */
private const val IRIS_CLEAR = .68f
/** The steel is rasterised this much finer than it shows, so it stays crisp while the plan flies. */
private const val LAYER_DETAIL = 1.3f
/** The signal bars of the rule, in dp. */
private val BARS = floatArrayOf(5f, 8f, 11f, 14f, 17f)
private const val BAR_WIDTH = 5f
private const val BAR_GAP = 3f

/**
 * The launch scene: a steel floor plan on which a Wi-Fi heat map blooms.
 *
 * The walls of the example apartment draw in as steel; a steel map pin drops onto the router and Wi-Fi arcs spring
 * open above its head; a survey walks through the rooms, and soft heat blooms under each measured point in the app's
 * signal colours. When the map is complete the steel charges in the accent and two rings leave the pin. The name,
 * five rising signal bars and the tagline sit under the plan. The text fades, the plan flies toward the viewer and
 * an iris opens from the pin head onto the workspace. A tap, Back, Enter or Escape runs that ending at once.
 */
internal class LaunchScene(
    context: Context, palette: Palette, private val lightTheme: Boolean, private val title: String, private val caption: String,
) : View(context) {
    private val density = resources.displayMetrics.density
    private val backdrop = palette.background
    private val accent = palette.accent
    private val textColor = palette.text
    private val muted = palette.muted
    private val plan = LaunchPlan(palette, lightTheme)
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val titlePaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
        textSize = sp(24f)
        letterSpacing = .05f
    }
    private val captionPaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        textSize = sp(14f)
        letterSpacing = .03f
    }
    private val matrix = Matrix()
    private val iris = RadialGradient(0f, 0f, 1f, intArrayOf(withAlpha(backdrop, 0f), withAlpha(backdrop, 0f), backdrop),
        floatArrayOf(0f, IRIS_CLEAR, 1f), Shader.TileMode.CLAMP)
    private val barGlow = RadialGradient(0f, 0f, 1f, intArrayOf(withAlpha(accent, .32f), withAlpha(accent, 0f)), null, Shader.TileMode.CLAMP)
    private val bars = Array(BARS.size) { bar(it, 0f) }
    private val barsCharged = Array(BARS.size) { bar(it, 1f) }
    private var coolLight: Shader? = null
    private var warmLight: Shader? = null
    private var rule: Shader? = null

    private var insetLeft = 0
    private var insetTop = 0
    private var insetRight = 0
    private var insetBottom = 0
    /** Pixels per scene unit, and where the scene's origin (the plan centre) lies. */
    private var markScale = 0f
    private var originX = 0f
    private var originY = 0f
    private var titleTop = 0f
    private var ruleY = 0f
    private var captionTop = 0f
    private var ruleHalf = 0f
    private var irisReach = 0f
    private var titleAscent = 0f
    private var captionAscent = 0f
    private var shownTitle = ""
    private var shownCaption = ""
    private var titleWidth = 0f
    private var captionWidth = 0f

    private var playing = false
    private var time = 0f
    private var skipped = 0f
    /** Runs the ending; set by the controller. */
    var onSkip: (() -> Unit)? = null

    /** The pin head, where the rings leave and the iris opens, in this view's coordinates. */
    val focusX get() = originX + G.TIP_X * markScale
    val focusY get() = originY + G.FOCUS_Y * markScale

    init {
        isClickable = true
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
    }

    /** Shows the scene at [millis] of its timeline with a skip that has run [skipped] of the ending. */
    fun show(millis: Float, skipped: Float) {
        playing = true
        time = millis
        this.skipped = skipped
        invalidate()
    }

    /** Covers the window with the backdrop until the first frames are steady. */
    fun hold() {
        playing = false
        invalidate()
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        if (isFocusable) requestFocus()
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) performClick()
        return true
    }

    override fun performClick(): Boolean {
        super.performClick()
        onSkip?.invoke()
        return true
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean = when (keyCode) {
        KeyEvent.KEYCODE_ESCAPE, KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER, KeyEvent.KEYCODE_SPACE,
        KeyEvent.KEYCODE_DPAD_CENTER -> performClick()
        else -> super.onKeyDown(keyCode, event)
    }

    override fun onApplyWindowInsets(insets: WindowInsets): WindowInsets {
        @Suppress("DEPRECATION")
        val safe = if (Build.VERSION.SDK_INT >= 30) {
            insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
                .let { intArrayOf(it.left, it.top, it.right, it.bottom) }
        } else {
            intArrayOf(insets.systemWindowInsetLeft, insets.systemWindowInsetTop, insets.systemWindowInsetRight, insets.systemWindowInsetBottom)
        }
        if (safe[0] != insetLeft || safe[1] != insetTop || safe[2] != insetRight || safe[3] != insetBottom) {
            insetLeft = safe[0]; insetTop = safe[1]; insetRight = safe[2]; insetBottom = safe[3]
            arrange(width, height)
            invalidate()
        }
        return insets
    }

    override fun onSizeChanged(width: Int, height: Int, oldWidth: Int, oldHeight: Int) {
        super.onSizeChanged(width, height, oldWidth, oldHeight)
        arrange(width, height)
    }

    /** Centres the plan and the text block under it in the safe area, the plan taking up to 40% of its height. */
    private fun arrange(width: Int, height: Int) {
        if (width <= 0 || height <= 0) return
        val roomWidth = max(1f, (width - insetLeft - insetRight).toFloat())
        val roomHeight = max(1f, (height - insetTop - insetBottom).toFloat())
        val maxText = max(0f, roomWidth - dp(32f))
        shownTitle = TextUtils.ellipsize(title, titlePaint, maxText, TextUtils.TruncateAt.END).toString()
        shownCaption = TextUtils.ellipsize(caption, captionPaint, maxText, TextUtils.TruncateAt.END).toString()
        titleWidth = titlePaint.measureText(shownTitle)
        captionWidth = captionPaint.measureText(shownCaption)
        val titleMetrics = titlePaint.fontMetrics
        val captionMetrics = captionPaint.fontMetrics
        titleAscent = titleMetrics.ascent
        captionAscent = captionMetrics.ascent

        val scale = min(roomHeight / density * .40f / G.MARK_HEIGHT, roomWidth / density * .64f / G.MARK_WIDTH)
        markScale = scale.coerceIn(.5f, 1.3f) * density
        val markHeight = G.MARK_HEIGHT * markScale
        val block = markHeight + dp(20f) + titleMetrics.descent - titleAscent + dp(13f) + dp(BARS.last()) + dp(9f) +
            captionMetrics.descent - captionAscent
        val centerX = insetLeft + roomWidth / 2f
        val top = insetTop + max(0f, (roomHeight - block) / 2f)
        originX = centerX
        originY = top - G.MARK_TOP * markScale
        titleTop = top + markHeight + dp(20f)
        ruleY = titleTop + titleMetrics.descent - titleAscent + dp(13f) + dp(BARS.last())
        captionTop = ruleY + dp(9f)
        ruleHalf = min(dp(110f), maxText / 2f)
        val fx = focusX
        val fy = focusY
        irisReach = max(max(hypot(fx, fy), hypot(width - fx, fy)), max(hypot(fx, height - fy), hypot(width - fx, height - fy)))
        plan.prepare(min(markScale * LAYER_DETAIL, 8f))

        val shortEdge = max(1f, min(width, height).toFloat())
        val cool = if (lightTheme) accent else COOL_LIGHT
        coolLight = RadialGradient(width * .94f, height * .06f, shortEdge * 1.1f,
            intArrayOf(withAlpha(cool, .09f), withAlpha(cool, .025f), withAlpha(cool, 0f)), null, Shader.TileMode.CLAMP)
        warmLight = RadialGradient(width * .03f, height * .98f, shortEdge * .85f,
            intArrayOf(withAlpha(WARM_LIGHT, .035f), withAlpha(WARM_LIGHT, 0f)), null, Shader.TileMode.CLAMP)
        rule = LinearGradient(centerX - ruleHalf, 0f, centerX + ruleHalf, 0f,
            intArrayOf(withAlpha(accent, 0f), accent, withAlpha(accent, 0f)), null, Shader.TileMode.CLAMP)
    }

    override fun onDraw(canvas: Canvas) {
        if (markScale <= 0f) {
            canvas.drawColor(backdrop)
            return
        }
        if (!playing) {
            // Drawn under the opaque backdrop while the first frames settle, so that the first visible frames do not
            // pay for shaders, paths and text.
            drawScene(canvas, T.WARM, 0f, 0f, 1f)
            canvas.drawColor(backdrop)
            return
        }
        val open = T.open(time, skipped)
        drawBackdrop(canvas, open)
        drawScene(canvas, time, T.leave(time, skipped), T.textLeave(time, skipped), 1f - open)
    }

    /** The backdrop around a soft round opening at the pin head: [hole] 0 covers the workspace, 1 shows it all. */
    private fun drawBackdrop(canvas: Canvas, hole: Float) {
        if (hole >= 1f) return
        fill.shader = null
        fill.color = backdrop
        if (hole > 0f) {
            val radius = max(1f, irisReach * hole / IRIS_CLEAR)
            matrix.setScale(radius, radius)
            matrix.postTranslate(focusX, focusY)
            iris.setLocalMatrix(matrix)
            fill.shader = iris
        }
        canvas.drawRect(0f, 0f, width.toFloat(), height.toFloat(), fill)
        fill.shader = null
    }

    /**
     * The corner lights, the plan and the text at intro time [t]. [leave] runs the flight of the plan, [textLeave] the
     * fade of the text, and [lights] dims the corner lights while the workspace shows.
     */
    private fun drawScene(canvas: Canvas, t: Float, leave: Float, textLeave: Float, lights: Float) {
        val out = 1f - Easing.STANDARD.at(leave)
        if (out <= 0f) return
        if (lights > 0f) {
            fill.alpha = alpha255(lights)
            fill.shader = coolLight
            canvas.drawRect(0f, 0f, width.toFloat(), height.toFloat(), fill)
            fill.shader = warmLight
            canvas.drawRect(0f, 0f, width.toFloat(), height.toFloat(), fill)
            fill.shader = null
        }
        val charge = T.charge(t)
        val flight = 1f + FLIGHT * Easing.ACCELERATE.at(leave)
        canvas.save()
        canvas.scale(flight, flight, focusX, focusY)
        canvas.translate(originX, originY)
        canvas.scale(markScale, markScale)
        plan.drawGlows(canvas, t, out, charge, dp(1.5f) / (markScale * flight))
        plan.drawMark(canvas, t, out, charge)
        canvas.restore()

        val words = out * (1f - Easing.STANDARD.at(textLeave))
        if (words <= 0f) return
        val shown = T.ease(t, T.TITLE_START, T.TITLE_END)
        if (shown > 0f) {
            titlePaint.color = withAlpha(mixColor(textColor, accent, charge * .85f), shown * words)
            canvas.drawText(shownTitle, originX - titleWidth / 2f, titleTop + dp(6f) * (1f - shown) - titleAscent, titlePaint)
        }
        drawRule(canvas, t, charge, words)
        val read = T.ease(t, T.CAPTION_START, T.CAPTION_END)
        if (read > 0f) {
            captionPaint.color = withAlpha(muted, read * words)
            canvas.drawText(shownCaption, originX - captionWidth / 2f, captionTop + dp(6f) * (1f - read) - captionAscent, captionPaint)
        }
    }

    /** A hairline that draws out from the centre with five signal bars rising on it, weak to strong. */
    private fun drawRule(canvas: Canvas, t: Float, charge: Float, words: Float) {
        val drawn = T.ease(t, T.RULE_START, T.RULE_END)
        if (drawn <= 0f) return
        val center = originX
        fill.shader = rule
        fill.alpha = alpha255((.55f + .45f * charge) * words)
        canvas.drawRect(center - ruleHalf * drawn, ruleY, center + ruleHalf * drawn, ruleY + dp(1.2f), fill)
        val any = T.ease(t, T.BAR_START, T.BAR_START + 120f)
        if (any > 0f) {
            canvas.save()
            canvas.translate(center, ruleY - dp(9f))
            canvas.scale(dp(30f), dp(20f))
            fill.shader = barGlow
            fill.alpha = alpha255((.45f + .55f * charge) * any * words)
            canvas.drawCircle(0f, 0f, 1f, fill)
            canvas.restore()
        }
        val total = BARS.size * dp(BAR_WIDTH) + (BARS.size - 1) * dp(BAR_GAP)
        val bottom = ruleY - dp(2.5f)
        for (i in BARS.indices) {
            val start = T.BAR_START + i * T.BAR_STAGGER
            val shown = T.ease(t, start, start + 120f) * words
            val height = dp(BARS[i]) * Easing.BACK.at(T.span(t, start, start + T.BAR_RISE))
            if (shown <= 0f || height <= 0f) continue
            val left = center - total / 2f + i * dp(BAR_WIDTH + BAR_GAP)
            matrix.setScale(1f, height)
            matrix.postTranslate(0f, bottom - height)
            for (lit in 0..1) {
                val opacity = if (lit == 0) shown else shown * charge
                if (opacity <= 0f) continue
                val shader = if (lit == 0) bars[i] else barsCharged[i]
                shader.setLocalMatrix(matrix)
                fill.shader = shader
                fill.alpha = alpha255(opacity)
                canvas.drawRect(left, bottom - height, left + dp(BAR_WIDTH), bottom, fill)
            }
        }
        fill.shader = null
    }

    /** A bar in the heat map's colour for its signal level, lit from above; [charge] brightens it. */
    private fun bar(index: Int, charge: Float): Shader {
        var color = signalColor(-90f + 50f * index / (BARS.size - 1))
        if (lightTheme) color = mixColor(color, textColor, .18f)
        color = mixColor(color, Color.WHITE, .3f * charge)
        return LinearGradient(0f, 0f, 0f, 1f, mixColor(color, Color.WHITE, .35f), color, Shader.TileMode.CLAMP)
    }

    private fun dp(value: Float) = value * density

    private fun sp(value: Float) = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, value, resources.displayMetrics)
}
