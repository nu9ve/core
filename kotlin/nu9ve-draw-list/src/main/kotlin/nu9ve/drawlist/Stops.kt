package nu9ve.drawlist

import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.roundToInt
import kotlin.math.sqrt

/**
 * The stops of a gradient for an API that interpolates with premultiplied alpha, as Android's.
 *
 * The list interpolates without premultiplying (§4). Where color and alpha change at once the two differ, so there it
 * has more stops between them: enough to stay within one level of 255.
 */
class Stops private constructor(
    val positions: FloatArray,
    /** Alpha, red, green and blue, 8 bits each, not premultiplied. */
    val colors: IntArray
) {
    companion object {
        /** Those of the gradient order at [at] of a checked list. At least two. */
        fun of(values: FloatArray, at: Int): Stops {
            val order = values[at].toInt()
            val first = at + Order.head(order)
            val count = values[at + Order.countAt(order)].toInt()
            if (count == 1) {
                val color = argb(values[first + 1].toInt(), values[first + 2])
                return Stops(floatArrayOf(0f, 1f), intArrayOf(color, color))
            }
            var total = 1
            for (n in 0 until count - 1) total += steps(values, first + n * 3)
            val positions = FloatArray(total)
            val colors = IntArray(total)
            var k = 0
            for (n in 0 until count - 1) {
                val from = first + n * 3
                val steps = steps(values, from)
                for (step in 0 until steps) {
                    val part = step.toFloat() / steps
                    positions[k] = mix(values[from], values[from + 3], part)
                    colors[k++] = between(values, from, part)
                }
            }
            val last = first + (count - 1) * 3
            positions[k] = values[last]
            colors[k] = argb(values[last + 1].toInt(), values[last + 2])
            return Stops(positions, colors)
        }

        /** In how many parts goes the stretch from the stop at [from] to the next. */
        private fun steps(values: FloatArray, from: Int): Int {
            if (values[from] == values[from + 3]) return 1
            val one = values[from + 1].toInt()
            val other = values[from + 4].toInt()
            val color = max(gap(one, other, 16), max(gap(one, other, 8), gap(one, other, 0)))
            // The premultiplied curve is a parabola: a straight stretch of it strays color × alpha / 4 at most, and
            // n stretches, n² times less.
            return max(1, ceil(sqrt(color * abs(values[from + 5] - values[from + 2]) / 4)).toInt())
        }

        private fun gap(one: Int, other: Int, shift: Int): Int = abs((one shr shift and 255) - (other shr shift and 255))

        private fun between(values: FloatArray, from: Int, part: Float): Int {
            val one = values[from + 1].toInt()
            val other = values[from + 4].toInt()
            var rgb = 0
            for (shift in 16 downTo 0 step 8) {
                val level = mix((one shr shift and 255).toFloat(), (other shr shift and 255).toFloat(), part)
                rgb = rgb or (level.roundToInt() shl shift)
            }
            return argb(rgb, mix(values[from + 2], values[from + 5], part))
        }

        private fun mix(from: Float, to: Float, part: Float): Float = from + (to - from) * part

        /** A color of the list and its alpha, in 32 bits. */
        fun argb(rgb: Int, alpha: Float): Int = ((alpha * 255).roundToInt() shl 24) or rgb
    }
}
