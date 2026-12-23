package nu9ve.drawlist.canvas

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.DashPathEffect
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import nu9ve.drawlist.DrawList
import nu9ve.drawlist.Order
import nu9ve.drawlist.Segment
import nu9ve.drawlist.Stops

/**
 * Paints lists of nu9ve-draw-list-v1 on a [Canvas]: of a view, of a bitmap or of a `Picture`, which can be recorded away
 * from the main thread.
 *
 * It keeps its paths and paints from one list to the next, so whoever paints many keeps one. Not from two threads at a
 * time.
 */
class DrawListPlayer {
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val paths = ArrayList<Path>()
    private val gradients = ArrayList<Gradient>()
    private val states = ArrayList<State>()
    private val clip = Path()
    private val cells = FloatArray(9)

    private var state = State()
    private var pathCount = 0

    /** Whether the canvas has the transform of the state on, over the one it came with. */
    private var isPlaced = false

    private class State {
        val matrix = Matrix()
        var isMoved = false
        var width = 1f
        var cap = 0
        var join = 0
        var miter = 10f
        var phase = 0f
        var dashes: FloatArray? = null
        var alpha = 1f

        fun copy(from: State) {
            matrix.set(from.matrix)
            isMoved = from.isMoved
            width = from.width
            cap = from.cap
            join = from.join
            miter = from.miter
            phase = from.phase
            dashes = from.dashes
            alpha = from.alpha
        }
    }

    /**
     * The space of [canvas] is the one of the list: origin at the top left, `y` down and one unit per output pixel. The
     * state of [canvas] is kept.
     */
    fun draw(list: DrawList, canvas: Canvas) {
        val values = list.values
        val kept = canvas.save()
        begin()
        try {
            var depth = 0
            var at = 0
            while (true) {
                when (values[at].toInt()) {
                    Order.END -> return
                    Order.SAVE -> {
                        lift(canvas)
                        canvas.save()
                        push(depth++)
                    }
                    Order.RESTORE -> {
                        lift(canvas)
                        canvas.restore()
                        pop(--depth)
                    }
                    Order.CLIP -> clip(values, at, canvas)
                    Order.TRANSFORM -> {
                        lift(canvas)
                        transform(values, at)
                    }
                    Order.PATH -> path(values, at)
                    Order.LINEAR, Order.RADIAL -> gradients += Gradient.of(values, at)
                    Order.FILL, Order.FILL_GRADIENT -> fill(values, at, canvas)
                    Order.STROKE, Order.STROKE_GRADIENT -> stroke(values, at, canvas)
                    else -> style(values, at)
                }
                at += Order.size(values, at)
            }
        } finally {
            canvas.restoreToCount(kept)
            gradients.clear()
        }
    }

    /** The list on a transparent bitmap. */
    fun bitmap(list: DrawList, width: Int, height: Int): Bitmap =
        Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also { draw(list, Canvas(it)) }

    // State

    private fun begin() {
        pathCount = 0
        isPlaced = false
        state.copy(START)
    }

    private fun push(depth: Int) {
        if (states.size == depth) states += State()
        states[depth].copy(state)
    }

    private fun pop(depth: Int) = state.copy(states[depth])

    private fun transform(values: FloatArray, at: Int) {
        // From (a b c d e f), by columns, to the rows of Android.
        cells[0] = values[at + 1]
        cells[1] = values[at + 3]
        cells[2] = values[at + 5]
        cells[3] = values[at + 2]
        cells[4] = values[at + 4]
        cells[5] = values[at + 6]
        cells[8] = 1f
        state.matrix.setValues(cells)
        state.isMoved = !state.matrix.isIdentity
    }

    /** Line, dashes and alpha. */
    private fun style(values: FloatArray, at: Int) {
        when (values[at].toInt()) {
            Order.LINE -> {
                state.width = values[at + 1]
                state.cap = values[at + 2].toInt()
                state.join = values[at + 3].toInt()
                state.miter = values[at + 4]
            }
            Order.DASH -> {
                val count = values[at + 2].toInt()
                state.phase = values[at + 1]
                state.dashes = if (count == 0) null else values.copyOfRange(at + 3, at + 3 + count)
            }
            Order.ALPHA -> state.alpha = values[at + 1]
        }
    }

    // The transform of a list is complete, not relative to the last one: it goes on over the canvas's own and comes off
    // before the next. So nothing is inverted, and no error adds up.

    private fun place(canvas: Canvas) {
        if (isPlaced || !state.isMoved) return
        canvas.save()
        canvas.concat(state.matrix)
        isPlaced = true
    }

    private fun lift(canvas: Canvas) {
        if (isPlaced) canvas.restore()
        isPlaced = false
    }

    // Shapes

    private fun path(values: FloatArray, at: Int) {
        if (pathCount == paths.size) paths += Path()
        val path = paths[pathCount++]
        path.rewind()
        var k = at + 2
        val end = k + values[at + 1].toInt()
        while (k < end) {
            val segment = values[k].toInt()
            when (segment) {
                Segment.MOVE -> path.moveTo(values[k + 1], values[k + 2])
                Segment.LINE -> path.lineTo(values[k + 1], values[k + 2])
                Segment.QUAD -> path.quadTo(values[k + 1], values[k + 2], values[k + 3], values[k + 4])
                Segment.CUBIC ->
                    path.cubicTo(values[k + 1], values[k + 2], values[k + 3], values[k + 4], values[k + 5], values[k + 6])
                else -> path.close()
            }
            k += Segment.size(segment)
        }
    }

    private fun path(values: FloatArray, at: Int, rule: Float): Path {
        val path = paths[values[at + 1].toInt()]
        val type = if (rule == 1f) Path.FillType.EVEN_ODD else Path.FillType.WINDING
        if (path.fillType != type) path.fillType = type
        return path
    }

    private fun clip(values: FloatArray, at: Int, canvas: Canvas) {
        // It outlives the transform, so it goes under it.
        lift(canvas)
        val path = path(values, at, values[at + 2])
        if (path.isEmpty) {
            canvas.clipRect(0, 0, 0, 0)
        } else if (state.isMoved) {
            path.transform(state.matrix, clip)
            canvas.clipPath(clip)
        } else {
            canvas.clipPath(path)
        }
    }

    private fun fill(values: FloatArray, at: Int, canvas: Canvas) {
        val isShaded = values[at].toInt() == Order.FILL_GRADIENT
        if (!ink(fill, values, at, isShaded)) return
        place(canvas)
        canvas.drawPath(path(values, at, values[at + if (isShaded) 3 else 4]), fill)
    }

    private fun stroke(values: FloatArray, at: Int, canvas: Canvas) {
        if (!ink(stroke, values, at, values[at].toInt() == Order.STROKE_GRADIENT)) return
        stroke.strokeWidth = state.width
        stroke.strokeCap = CAPS[state.cap]
        stroke.strokeJoin = JOINS[state.join]
        stroke.strokeMiter = state.miter
        stroke.pathEffect = state.dashes?.let { DashPathEffect(it, state.phase) }
        place(canvas)
        canvas.drawPath(paths[values[at + 1].toInt()], stroke)
    }

    /** Puts the color or the gradient on [paint]. False if it paints nothing. */
    private fun ink(paint: Paint, values: FloatArray, at: Int, isShaded: Boolean): Boolean {
        if (!isShaded) {
            paint.shader = null
            paint.color = Stops.argb(values[at + 2].toInt(), values[at + 3] * state.alpha)
            return true
        }
        val gradient = gradients[values[at + 2].toInt()]
        if (gradient.shader == null) return false
        paint.shader = gradient.shader
        paint.color = Stops.argb(0, state.alpha)
        return true
    }

    private companion object {
        val START = State()
        val CAPS = arrayOf(Paint.Cap.BUTT, Paint.Cap.ROUND, Paint.Cap.SQUARE)
        val JOINS = arrayOf(Paint.Join.MITER, Paint.Join.ROUND, Paint.Join.BEVEL)
    }
}
