package com.siarheisinelnikau.wifimap.presentation

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorFilter
import android.graphics.LightingColorFilter
import android.graphics.LinearGradient
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.PorterDuffColorFilter
import android.graphics.RadialGradient
import android.graphics.RectF
import android.graphics.Shader
import com.siarheisinelnikau.wifimap.domain.Heatmaps
import com.siarheisinelnikau.wifimap.domain.Metric
import com.siarheisinelnikau.wifimap.presentation.SplashTimeline as T
import kotlin.math.abs
import kotlin.math.acos
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sin

/** The scene's shapes in its own units (1 unit = 1 dp at scale 1), origin at the plan centre. */
internal object PlanGeometry {
    /** The example project's floor plan (`Project.demo`) in plan pixels, and units per plan pixel. */
    const val CENTER_X = 500f; const val CENTER_Y = 350f; const val SCALE = .23f
    /** Outer walls, walked clockwise from the bottom-left corner. */
    val OUTLINE = floatArrayOf(40f, 660f, 40f, 40f, 960f, 40f, 960f, 660f, 40f, 660f)
    /** Inner walls, each drawn from its first point. */
    val PARTITIONS = floatArrayOf(410f, 40f, 410f, 300f, 410f, 660f, 410f, 390f, 410f, 350f, 710f, 350f, 960f, 350f, 800f, 350f)
    const val WALL = 4.4f
    /** The pin's tip stands on the router; the centre of its head is the focal point of the scene. */
    const val ROUTER_X = 500f; const val ROUTER_Y = 200f; const val ROUTER_DBM = -38f
    const val PIN_HEIGHT = 40f; const val PIN_RADIUS = 15f; const val EYE_RADIUS = 6.5f; const val PIN_DROP = 26f
    val ARC_RADII = floatArrayOf(25f, 35f, 45f)
    val ARC_WIDTHS = floatArrayOf(4.2f, 3.8f, 3.4f)
    val ARC_OPACITY = floatArrayOf(1f, .88f, .76f)
    const val ARC_HALF_ANGLE = 42f
    /** The survey walk in plan pixels with the signal measured at each point (dBm); NaN is a doorway. */
    val WALK = floatArrayOf(
        500f, 200f, Float.NaN, 650f, 120f, -49f, 800f, 170f, -61f, 755f, 350f, Float.NaN, 850f, 540f, -80f,
        550f, 510f, -67f, 410f, 372f, Float.NaN, 340f, 570f, -74f, 160f, 500f, -78f, 150f, 150f, -70f, 300f, 220f, -59f,
    )
    const val POINT_RADIUS = 2.6f; const val ROUTER_HEAT = 58f; const val POINT_HEAT = 46f
    /** Vertical extent of the mark (arcs to ground shadow) and its width. */
    const val MARK_TOP = -122f; const val MARK_HEIGHT = 200f; const val MARK_WIDTH = 220f
    /** The halo as a share of the mark height, and the accent bloom at the charge as a share of the halo. */
    const val HALO = 1.05f; const val BLOOM = .62f

    fun x(planX: Float) = (planX - CENTER_X) * SCALE
    fun y(planY: Float) = (planY - CENTER_Y) * SCALE
    val TIP_X = x(ROUTER_X)
    val TIP_Y = y(ROUTER_Y)
    val FOCUS_Y = TIP_Y - PIN_HEIGHT
}

private typealias G = PlanGeometry

private const val CHARGE_DEPTH = .82f
/** Heat blobs grow up to this much brighter at the charge; their shader holds that headroom. */
private const val HEAT_HEADROOM = 1.25f

internal fun mixColor(from: Int, to: Int, fraction: Float): Int {
    val f = T.clamp(fraction)
    fun channel(a: Int, b: Int) = (a + (b - a) * f).roundToInt()
    return Color.argb(channel(Color.alpha(from), Color.alpha(to)), channel(Color.red(from), Color.red(to)),
        channel(Color.green(from), Color.green(to)), channel(Color.blue(from), Color.blue(to)))
}

internal fun withAlpha(color: Int, opacity: Float) = (color and 0xFFFFFF) or ((T.clamp(opacity) * Color.alpha(color)).roundToInt() shl 24)

internal fun alpha255(opacity: Float) = (T.clamp(opacity) * 255f).roundToInt()

internal fun signalColor(dbm: Float) = Heatmaps.color(dbm, Metric.RssiDbm, false) or Color.BLACK

/**
 * The mark of the launch scene: the steel floor plan of the example project, the heat map that blooms on it during
 * a survey walk, the steel pin on the router with its Wi-Fi arcs, and the glows behind them. Everything is drawn in
 * scene units; the steel walls and the pin are rasterised once at the rendering scale, so a frame only clips, moves
 * and tints finished images.
 */
internal class LaunchPlan(p: Palette, private val lightTheme: Boolean) {
    private val background = p.background
    private val accent = p.accent
    private val shade: Int
    private val body: Int
    private val light: Int

    init {
        if (lightTheme) {
            shade = mixColor(p.text, accent, .25f)
            body = mixColor(p.muted, accent, .30f)
            light = mixColor(accent, background, .48f)
        } else {
            val steel = mixColor(p.muted, p.border, .30f)
            shade = mixColor(mixColor(steel, background, .78f), accent, .12f)
            body = mixColor(steel, background, .32f)
            light = mixColor(steel, Color.WHITE, .86f)
        }
    }

    /** Multiplying by the accent keeps the bevels of the steel while it takes the accent colour. */
    private val charged: ColorFilter = LightingColorFilter(accent and 0xFFFFFF, 0)
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE; strokeCap = Paint.Cap.ROUND; strokeJoin = Paint.Join.ROUND
    }
    private val image = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
    private val matrix = Matrix()
    private val oval = RectF()
    private val drawn = Path()
    private val clip = Path()
    private val bars = Path()
    private val outline = Path()
    private val corners = FloatArray(8)
    private val heads = FloatArray(16)
    private val floor = RectF(G.x(G.OUTLINE[2]), G.y(G.OUTLINE[3]), G.x(G.OUTLINE[6]), G.y(G.OUTLINE[7]))
    private val wallBounds = RectF(floor.left - 5f, floor.top - 5f, floor.right + 5f, floor.bottom + 5f)
    private val pinBounds = RectF(G.TIP_X - G.PIN_RADIUS - 2f, G.FOCUS_Y - G.PIN_RADIUS - 2f,
        G.TIP_X + G.PIN_RADIUS + 3f, G.TIP_Y + 3f)
    private val stops = G.WALK.size / 3
    private val lengths = FloatArray(stops)
    private val walkLength: Float
    private var walls: Bitmap? = null
    private var pin: Bitmap? = null
    private var detail = 0f

    private val gold = signalColor(G.ROUTER_DBM)
    private val halo = radial(intArrayOf(mixColor(background, accent, .30f), withAlpha(mixColor(background, accent, .13f), .64f), 0), .5f)
    private val bloom = radial(intArrayOf(withAlpha(accent, .42f), withAlpha(accent, .12f), 0), .45f)
    private val groundShadow = radial(intArrayOf(withAlpha(Color.BLACK, if (lightTheme) .20f else .55f), 0), null)
    private val pinShadow = radial(intArrayOf(withAlpha(Color.BLACK, if (lightTheme) .28f else .6f), 0), null)
    private val penGlow = radial(intArrayOf(mixColor(accent, Color.WHITE, .5f), withAlpha(accent, .4f), 0), .35f)
    private val walkHead = radial(intArrayOf(withAlpha(mixColor(accent, Color.WHITE, .4f), .85f), withAlpha(accent, .35f), 0), .4f)
    private val heat = radial(intArrayOf(withAlpha(Color.WHITE, .58f * HEAT_HEADROOM), withAlpha(Color.WHITE, .30f * HEAT_HEADROOM), 0), .42f)
    private val eyeGlow = radial(intArrayOf(withAlpha(mixColor(gold, accent, .5f), .5f), withAlpha(accent, .16f), 0), .45f)
    private val specular = radial(intArrayOf(withAlpha(Color.WHITE, if (lightTheme) .35f else .45f), 0), null)
    private val jewel = jewel(.2f)
    private val jewelCharged = jewel(.6f)
    private val floorShader = LinearGradient(floor.left, floor.top, floor.right, floor.bottom,
        if (lightTheme) mixColor(background, body, .10f) else mixColor(background, light, .09f),
        if (lightTheme) mixColor(background, body, .16f) else mixColor(background, shade, .10f), Shader.TileMode.CLAMP)
    /** A stripe on the axis of the reference glint, from the lower left of the plan to the upper right. */
    private val glint = LinearGradient(-150f, 85f, 150f, -85f,
        intArrayOf(0, 0, mixColor(Color.WHITE, accent, .10f), 0, 0), floatArrayOf(0f, .465f, .5f, .535f, 1f), Shader.TileMode.CLAMP)
    private val arcShader = LinearGradient(-1f, 0f, 1f, 0f,
        intArrayOf(tone(.95f, .85f), tone(.72f, .55f), tone(.45f, .42f), tone(.72f, .55f), tone(.92f, .80f)),
        floatArrayOf(0f, .30f, .50f, .70f, 1f), Shader.TileMode.CLAMP)

    init {
        var total = 0f
        for (i in 1 until stops) {
            total += hypot(G.x(G.WALK[3 * i]) - G.x(G.WALK[3 * i - 3]), G.y(G.WALK[3 * i + 1]) - G.y(G.WALK[3 * i - 2]))
            lengths[i] = total
        }
        walkLength = total
        val reach = acos(G.PIN_RADIUS / G.PIN_HEIGHT)
        for (i in 0..48) {
            val angle = reach + (2 * Math.PI.toFloat() - 2 * reach) * i / 48f
            val px = G.TIP_X + sin(angle) * G.PIN_RADIUS
            val py = G.FOCUS_Y + cos(angle) * G.PIN_RADIUS
            if (i == 0) outline.moveTo(px, py) else outline.lineTo(px, py)
        }
        outline.lineTo(G.TIP_X, G.TIP_Y)
        outline.close()
        forEachBar(1f, FloatArray(4) { 1f }) { _, _, _ -> addQuad(bars) }
    }

    /** Rasterises the steel at [scale] pixels per unit, unless it already is close to that. */
    fun prepare(scale: Float) {
        if (scale <= 0f || abs(scale - detail) <= detail * .02f) return
        detail = scale
        walls = layer(wallBounds, scale, ::paintWalls)
        pin = layer(pinBounds, scale, ::paintPin)
    }

    /** The room light behind the plan, the accent it takes at the charge and the two rings leaving the pin head. */
    fun drawGlows(c: Canvas, t: Float, out: Float, charge: Float, ringWidth: Float) {
        val radius = G.MARK_HEIGHT * G.HALO
        disc(c, halo, 0f, -40f, radius, radius, out)
        if (charge > 0f) disc(c, bloom, G.TIP_X, G.FOCUS_Y, radius * G.BLOOM, radius * G.BLOOM, charge * out)
        pulse(c, T.span(t, T.PULSE_START, T.PULSE_START + T.PULSE_LENGTH), out, ringWidth)
        pulse(c, T.span(t, T.PULSE_SECOND, T.PULSE_SECOND + T.PULSE_LENGTH), .7f * out, ringWidth)
    }

    private fun pulse(c: Canvas, pulse: Float, strength: Float, width: Float) {
        if (pulse <= 0f || pulse >= 1f) return
        stroke.shader = null
        stroke.colorFilter = null
        stroke.strokeWidth = width
        stroke.color = withAlpha(accent, .5f * (1f - pulse) * (1f - pulse) * strength)
        c.drawCircle(G.TIP_X, G.FOCUS_Y, G.MARK_HEIGHT * (.10f + 1.05f * Easing.STANDARD.at(pulse)), stroke)
    }

    fun drawMark(c: Canvas, t: Float, out: Float, charge: Float) {
        disc(c, groundShadow, 0f, floor.bottom + G.WALL * .9f, floor.width() * .56f, 7f, T.ease(t, 0f, T.REVEAL_END) * out)
        val shown = T.ease(t, T.FLOOR_START, T.FLOOR_END) * out
        if (shown > 0f) {
            fill.shader = floorShader
            fill.alpha = alpha255(shown)
            c.drawRect(floor, fill)
            fill.shader = null
        }
        drawHeat(c, t, out * (1f + .25f * charge))
        drawSurvey(c, t, out)
        drawWalls(c, t, out, charge)
        drawPin(c, t, out, charge)
        drawArcs(c, t, out)
    }

    /** Soft heat under the router and under each measured point, in the app's signal colours, kept inside the plan. */
    private fun drawHeat(c: Canvas, t: Float, strength: Float) {
        c.save()
        c.clipRect(floor)
        bloom(c, t, G.TIP_X, G.TIP_Y, G.ROUTER_HEAT, G.ROUTER_DBM, T.ROUTER_BLOOM, strength)
        for (i in 0 until stops) {
            val dbm = G.WALK[3 * i + 2]
            if (!dbm.isNaN()) bloom(c, t, G.x(G.WALK[3 * i]), G.y(G.WALK[3 * i + 1]), G.POINT_HEAT, dbm, arrival(i), strength)
        }
        c.restore()
    }

    private fun bloom(c: Canvas, t: Float, x: Float, y: Float, radius: Float, dbm: Float, start: Float, strength: Float) {
        val grown = T.span(t, start, start + T.BLOOM)
        if (grown <= 0f) return
        val settled = Easing.DECELERATE.at(grown)
        val color = mixColor(accent, signalColor(dbm), settled)
        val r = radius * (.3f + .7f * settled)
        val opacity = T.ease(t, start, start + T.BLOOM * .3f) * strength / HEAT_HEADROOM
        disc(c, heat, x, y, r, r, opacity, PorterDuffColorFilter(color, PorterDuff.Mode.SRC_IN))
    }

    /** When the walk reaches stop [index]. */
    private fun arrival(index: Int) = T.WALK_START + (T.WALK_END - T.WALK_START) * lengths[index] / walkLength

    /** The walk's trail as far as it has come, a light at its head, and each measured point popping in. */
    private fun drawSurvey(c: Canvas, t: Float, out: Float) {
        val walked = T.span(t, T.WALK_START, T.WALK_END)
        if (walked <= 0f) return
        val reached = walked * walkLength
        var hx = G.x(G.WALK[0])
        var hy = G.y(G.WALK[1])
        drawn.rewind()
        drawn.moveTo(hx, hy)
        for (i in 1 until stops) {
            val bx = G.x(G.WALK[3 * i])
            val by = G.y(G.WALK[3 * i + 1])
            if (reached >= lengths[i]) {
                hx = bx; hy = by
                drawn.lineTo(hx, hy)
                continue
            }
            val share = (reached - lengths[i - 1]) / (lengths[i] - lengths[i - 1])
            hx += (bx - hx) * share; hy += (by - hy) * share
            drawn.lineTo(hx, hy)
            break
        }
        stroke.shader = null
        stroke.colorFilter = null
        stroke.strokeWidth = 1f
        stroke.color = withAlpha(if (lightTheme) shade else light, .38f * out)
        c.drawPath(drawn, stroke)
        drawn.rewind()
        if (walked < 1f) disc(c, walkHead, hx, hy, 7f, 7f, out)
        for (i in 0 until stops) {
            if (G.WALK[3 * i + 2].isNaN()) continue
            val start = arrival(i)
            val shown = T.ease(t, start, start + 120f) * out
            if (shown <= 0f) continue
            val pop = Easing.BACK.at(T.span(t, start, start + T.POINT_POP))
            val x = G.x(G.WALK[3 * i])
            val y = G.y(G.WALK[3 * i + 1])
            fill.color = if (lightTheme) withAlpha(Color.WHITE, .9f * shown) else withAlpha(background, .75f * shown)
            c.drawCircle(x, y, (G.POINT_RADIUS + 1.1f) * pop, fill)
            fill.color = withAlpha(if (lightTheme) shade else light, shown)
            c.drawCircle(x, y, G.POINT_RADIUS * pop, fill)
        }
    }

    private val partitionShares = FloatArray(4)
    private val allDrawn = FloatArray(4) { 1f }

    /** The steel walls as far as they are drawn: the finished raster seen through the drawn pieces. */
    private fun drawWalls(c: Canvas, t: Float, out: Float, charge: Float) {
        val layer = walls ?: return
        val perimeter = T.ease(t, 0f, T.PERIMETER_END)
        if (perimeter <= 0f) return
        var complete = perimeter >= 1f
        for (k in 0 until 4) {
            val start = T.PARTITION_START + k * T.PARTITION_STAGGER
            partitionShares[k] = Easing.DECELERATE.at(T.span(t, start, start + T.PARTITION_DRAW))
            if (partitionShares[k] < 1f) complete = false
        }
        var count = 0
        if (!complete) {
            drawn.rewind()
            clip.rewind()
            forEachBar(perimeter, partitionShares) { x, y, share ->
                addQuad(drawn)
                var left = corners[0]; var top = corners[1]; var right = left; var bottom = top
                for (i in 2 until 8 step 2) {
                    left = min(left, corners[i]); right = max(right, corners[i])
                    top = min(top, corners[i + 1]); bottom = max(bottom, corners[i + 1])
                }
                // The depth of the wall lies a little to the right and below it.
                clip.addRect(left - .6f, top - .6f, right + 1.5f, bottom + 2.4f, Path.Direction.CW)
                if (share < 1f && count < heads.size / 3) {
                    heads[3 * count] = x; heads[3 * count + 1] = y; heads[3 * count + 2] = share
                    count++
                }
            }
        }
        c.save()
        if (!complete) c.clipPath(clip)
        image.colorFilter = null
        image.alpha = alpha255(out)
        c.drawBitmap(layer, null, wallBounds, image)
        if (charge > 0f) {
            image.colorFilter = charged
            image.alpha = alpha255(out * charge * CHARGE_DEPTH)
            c.drawBitmap(layer, null, wallBounds, image)
            image.colorFilter = null
        }
        c.restore()
        shine(c, t, if (complete) bars else drawn, (.66f - .30f * charge) * out)
        // The pen that draws each wall glows at its head.
        for (h in 0 until count) {
            val share = heads[3 * h + 2]
            disc(c, penGlow, heads[3 * h], heads[3 * h + 1], 9f, 9f, .6f * (1f - share * share * share * share) * out)
        }
    }

    /**
     * Walks the walls as far as they are drawn: the outline to [perimeter] of its length, each inner wall to its share
     * in [partitions]. For each drawn piece [corners] holds its quad and [piece] gets the pen's end and progress.
     */
    private inline fun forEachBar(perimeter: Float, partitions: FloatArray, piece: (Float, Float, Float) -> Unit) {
        val o = G.OUTLINE
        var total = 0f
        for (s in 0 until 4) total += hypot(G.x(o[2 * s + 2]) - G.x(o[2 * s]), G.y(o[2 * s + 3]) - G.y(o[2 * s + 1]))
        var left = perimeter * total
        for (s in 0 until 4) {
            if (left <= 0f) break
            val ax = G.x(o[2 * s]); val ay = G.y(o[2 * s + 1])
            val bx = G.x(o[2 * s + 2]); val by = G.y(o[2 * s + 3])
            val length = hypot(bx - ax, by - ay)
            val share = min(1f, left / length)
            val ex = ax + (bx - ax) * share; val ey = ay + (by - ay) * share
            quad(ax, ay, ex, ey, true)
            piece(ex, ey, if (share < 1f) perimeter else 1f)
            left -= length
        }
        for (k in 0 until 4) {
            val share = partitions[k]
            if (share <= 0f) continue
            val w = G.PARTITIONS
            val ax = G.x(w[4 * k]); val ay = G.y(w[4 * k + 1])
            val ex = ax + (G.x(w[4 * k + 2]) - ax) * share; val ey = ay + (G.y(w[4 * k + 3]) - ay) * share
            quad(ax, ay, ex, ey, false)
            piece(ex, ey, share)
        }
    }

    /** A wall from (ax, ay) to (bx, by) as a rectangle with a square end (and start, if [startCap]). */
    private fun quad(ax: Float, ay: Float, bx: Float, by: Float, startCap: Boolean) {
        val length = hypot(bx - ax, by - ay)
        val ux = if (length > 0f) (bx - ax) / length else 0f
        val uy = if (length > 0f) (by - ay) / length else 0f
        val half = G.WALL / 2f
        val sx = -uy * half; val sy = ux * half
        val fx = if (startCap) ax - ux * half else ax; val fy = if (startCap) ay - uy * half else ay
        val tx = bx + ux * half; val ty = by + uy * half
        corners[0] = fx + sx; corners[1] = fy + sy; corners[2] = tx + sx; corners[3] = ty + sy
        corners[4] = tx - sx; corners[5] = ty - sy; corners[6] = fx - sx; corners[7] = fy - sy
    }

    /** Adds the current quad, always clockwise, so overlapping walls join instead of cancelling out. */
    private fun addQuad(path: Path) {
        val cross = (corners[2] - corners[0]) * (corners[7] - corners[1]) - (corners[3] - corners[1]) * (corners[6] - corners[0])
        path.moveTo(corners[0], corners[1])
        for (i in 1..3) {
            val k = if (cross >= 0f) i else 4 - i
            path.lineTo(corners[2 * k], corners[2 * k + 1])
        }
        path.close()
    }

    /** The steel pin drops onto the router with a back overshoot; its eye is a gold light that brightens at the charge. */
    private fun drawPin(c: Canvas, t: Float, out: Float, charge: Float) {
        val shown = T.ease(t, T.PIN_START, T.PIN_START + T.PIN_VISIBLE) * out
        if (shown <= 0f) return
        val progress = T.span(t, T.PIN_START, T.PIN_END)
        val landed = Easing.DECELERATE.at(progress)
        disc(c, pinShadow, G.TIP_X, G.TIP_Y + .6f, 9f * (.4f + .6f * landed), 2.6f, landed * shown)
        c.save()
        c.translate(0f, -G.PIN_DROP * (1f - Easing.BACK.at(progress)))
        val grow = .86f + .14f * landed
        c.scale(grow, grow, G.TIP_X, G.TIP_Y)
        pin?.let { layer ->
            image.colorFilter = null
            image.alpha = alpha255(shown)
            c.drawBitmap(layer, null, pinBounds, image)
            if (charge > 0f) {
                image.colorFilter = charged
                image.alpha = alpha255(shown * charge * CHARGE_DEPTH)
                c.drawBitmap(layer, null, pinBounds, image)
                image.colorFilter = null
            }
        }
        shine(c, t, outline, (.66f - .30f * charge) * shown)
        disc(c, eyeGlow, G.TIP_X, G.FOCUS_Y, 13f, 13f, (.35f + .65f * charge) * shown)
        fill.shader = jewel
        fill.alpha = alpha255(shown)
        c.drawCircle(G.TIP_X, G.FOCUS_Y, G.EYE_RADIUS, fill)
        if (charge > 0f) {
            fill.shader = jewelCharged
            fill.alpha = alpha255(shown * charge)
            c.drawCircle(G.TIP_X, G.FOCUS_Y, G.EYE_RADIUS, fill)
        }
        fill.shader = null
        disc(c, specular, G.TIP_X - 6f, G.FOCUS_Y - 7f, 6f, 6f, shown)
        c.restore()
    }

    /** Three steel Wi-Fi arcs spring open above the pin head, inner first, and charge one after another. */
    private fun drawArcs(c: Canvas, t: Float, out: Float) {
        for (i in 0 until 3) {
            val start = T.ARC_START + i * T.ARC_STAGGER
            val opacity = T.ease(t, start, start + T.ARC_VISIBLE) * out * G.ARC_OPACITY[i]
            if (opacity <= 0f) continue
            val open = Easing.SPRING.at(T.span(t, start, start + T.ARC_OPEN))
            val radius = G.ARC_RADII[i] * (.55f + .45f * open)
            val half = G.ARC_HALF_ANGLE * (.12f + .88f * open)
            val width = G.ARC_WIDTHS[i]
            val arcCharge = T.charge(t, (i + 1) * T.CHARGE_STAGGER)
            oval.set(G.TIP_X - radius, G.FOCUS_Y - radius, G.TIP_X + radius, G.FOCUS_Y + radius)
            matrix.setScale(radius * .7f, radius * .7f)
            matrix.postTranslate(G.TIP_X, G.FOCUS_Y)
            arcShader.setLocalMatrix(matrix)
            stroke.shader = arcShader
            stroke.strokeWidth = width
            stroke.alpha = alpha255(opacity)
            c.drawArc(oval, -90f - half, 2f * half, false, stroke)
            if (arcCharge > 0f) {
                stroke.colorFilter = charged
                stroke.alpha = alpha255(opacity * arcCharge * CHARGE_DEPTH)
                c.drawArc(oval, -90f - half, 2f * half, false, stroke)
                stroke.colorFilter = null
            }
            glintAt(t)?.let { shader ->
                stroke.shader = shader
                stroke.alpha = alpha255((.66f - .30f * arcCharge) * opacity)
                c.drawArc(oval, -90f - half, 2f * half, false, stroke)
            }
            stroke.shader = null
            stroke.strokeWidth = .45f
            stroke.color = tone(.98f, .55f * opacity)
            val edge = radius + width * .18f
            oval.set(G.TIP_X - edge, G.FOCUS_Y - edge, G.TIP_X + edge, G.FOCUS_Y + edge)
            c.drawArc(oval, -90f - half, 2f * half, false, stroke)
        }
    }

    /** The glint across a steel [shape], if it is passing. */
    private fun shine(c: Canvas, t: Float, shape: Path, opacity: Float) {
        if (opacity <= 0f) return
        fill.shader = glintAt(t) ?: return
        fill.alpha = alpha255(opacity)
        c.drawPath(shape, fill)
        fill.shader = null
    }

    private fun glintAt(t: Float): Shader? {
        if (t < T.GLINT_START || t > T.GLINT_END) return null
        val shift = .08f + .84f * T.span(t, T.GLINT_START, T.GLINT_END) - .5f
        matrix.setTranslate(300f * shift, -170f * shift)
        glint.setLocalMatrix(matrix)
        return glint
    }

    /** A unit radial [shader] stretched to [rx] by [ry] around (x, y). */
    private fun disc(c: Canvas, shader: Shader, x: Float, y: Float, rx: Float, ry: Float, opacity: Float, filter: ColorFilter? = null) {
        if (opacity <= 0f || rx <= 0f || ry <= 0f) return
        c.save()
        c.translate(x, y)
        c.scale(rx, ry)
        fill.shader = shader
        fill.colorFilter = filter
        fill.alpha = alpha255(opacity)
        c.drawCircle(0f, 0f, 1f, fill)
        fill.shader = null
        fill.colorFilter = null
        c.restore()
    }

    private fun radial(colors: IntArray, middle: Float?) =
        RadialGradient(0f, 0f, 1f, colors, middle?.let { floatArrayOf(0f, it, 1f) }, Shader.TileMode.CLAMP)

    private fun jewel(lift: Float): Shader {
        val lit = mixColor(gold, Color.WHITE, lift)
        return LinearGradient(G.TIP_X - 4f, G.FOCUS_Y - 5f, G.TIP_X + 4f, G.FOCUS_Y + 5f,
            intArrayOf(mixColor(lit, Color.WHITE, .55f), lit, mixColor(gold, Color.BLACK, .35f)), null, Shader.TileMode.CLAMP)
    }

    /** A three-point steel ramp: level 0 is the deepest shadow and 1 the brightest edge. */
    private fun tone(level: Float, opacity: Float = 1f): Int {
        val l = T.clamp(level)
        return withAlpha(if (l < .5f) mixColor(shade, body, l * 2f) else mixColor(body, light, (l - .5f) * 2f), opacity)
    }

    private fun layer(bounds: RectF, scale: Float, paint: (Canvas) -> Unit): Bitmap {
        val bitmap = Bitmap.createBitmap(max(1, ceil(bounds.width() * scale).toInt()),
            max(1, ceil(bounds.height() * scale).toInt()), Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.scale(bitmap.width / bounds.width(), bitmap.height / bounds.height())
        canvas.translate(-bounds.left, -bounds.top)
        paint(canvas)
        return bitmap
    }

    /** Bevelled steel walls on a soft depth, with a thin bright edge along the lit side of each. */
    private fun paintWalls(c: Canvas) {
        val fx = floor.left - 4f; val fy = floor.top - 4f; val tx = floor.right + 4f; val ty = floor.bottom + 4f
        drawn.set(bars)
        drawn.offset(.9f, 1.8f)
        fill.alpha = 255
        fill.shader = LinearGradient(fx, fy, tx, ty, intArrayOf(tone(.95f, .9f), tone(0f, .9f), tone(.5f, .9f)), null, Shader.TileMode.CLAMP)
        c.drawPath(drawn, fill)
        fill.shader = LinearGradient(fx, fy, tx, ty, intArrayOf(tone(1f), tone(.80f), tone(.30f), tone(.97f), tone(.56f)),
            floatArrayOf(0f, .38f, .57f, .72f, 1f), Shader.TileMode.CLAMP)
        c.drawPath(bars, fill)
        fill.shader = null
        drawn.rewind()
        stroke.shader = null
        stroke.strokeCap = Paint.Cap.BUTT
        stroke.strokeWidth = .45f
        stroke.color = tone(.98f, .55f)
        forEachBar(1f, allDrawn) { _, _, _ ->
            c.drawLine(corners[6], corners[7], corners[0], corners[1], stroke)
            c.drawLine(corners[0], corners[1], corners[2], corners[3], stroke)
        }
        stroke.strokeCap = Paint.Cap.ROUND
    }

    /** The pin's steel: a teardrop on a soft depth, the socket of its eye cut in, and a bright rim. */
    private fun paintPin(c: Canvas) {
        val r = G.PIN_RADIUS; val hx = G.TIP_X; val hy = G.FOCUS_Y
        val fx = hx - r; val fy = hy - r; val tx = hx + r * .6f; val ty = G.TIP_Y
        drawn.set(outline)
        drawn.offset(1.1f, 2f)
        fill.alpha = 255
        fill.shader = LinearGradient(fx, fy, tx, ty, intArrayOf(tone(.9f, .9f), tone(0f, .9f), tone(.35f, .9f)),
            floatArrayOf(0f, .55f, 1f), Shader.TileMode.CLAMP)
        c.drawPath(drawn, fill)
        drawn.rewind()
        fill.shader = LinearGradient(fx, fy, tx, ty, intArrayOf(tone(1f), tone(.84f), tone(.32f), tone(.92f), tone(.5f)),
            floatArrayOf(0f, .34f, .58f, .78f, 1f), Shader.TileMode.CLAMP)
        c.drawPath(outline, fill)
        fill.shader = LinearGradient(hx - 5f, hy - 7f, hx + 5f, hy + 7f, tone(.05f), tone(.9f), Shader.TileMode.CLAMP)
        c.drawCircle(hx, hy, G.EYE_RADIUS + 1.3f, fill)
        fill.shader = null
        stroke.shader = null
        stroke.strokeWidth = .45f
        stroke.color = tone(.98f, .6f)
        oval.set(hx - r + .4f, hy - r + .4f, hx + r - .4f, hy + r - .4f)
        c.drawArc(oval, 194.4f, 111.6f, false, stroke)
    }
}
