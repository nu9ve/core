package nu9ve.drawlist.canvas

import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.RadialGradient
import android.graphics.Shader
import nu9ve.drawlist.Order
import nu9ve.drawlist.Stops

/** A gradient of the list. Without [shader] it paints nothing: two equal points, or two equal circles (§4). */
internal class Gradient private constructor(val shader: Shader?) {
    companion object {
        /** Android asks for a last circle larger than nothing. */
        private const val POINT = 1e-4f

        fun of(values: FloatArray, at: Int): Gradient =
            Gradient(if (values[at].toInt() == Order.LINEAR) linear(values, at) else radial(values, at))

        private fun linear(values: FloatArray, at: Int): Shader? {
            val (x0, y0, x1, y1) = FloatArray(4) { values[at + 1 + it] }
            if (x0 == x1 && y0 == y1) return null
            val stops = Stops.of(values, at)
            return LinearGradient(x0, y0, x1, y1, stops.colors, stops.positions, Shader.TileMode.CLAMP)
        }

        private fun radial(values: FloatArray, at: Int): Shader? {
            val (x0, y0, r0) = FloatArray(3) { values[at + 1 + it] }
            val (x1, y1, r1) = FloatArray(3) { values[at + 4 + it] }
            if (x0 == x1 && y0 == y1 && r0 == r1) return null
            val stops = Stops.of(values, at)
            val colors = LongArray(stops.colors.size) { Color.pack(stops.colors[it]) }
            return RadialGradient(x0, y0, r0, x1, y1, maxOf(r1, POINT), colors, stops.positions, Shader.TileMode.CLAMP)
        }
    }
}
