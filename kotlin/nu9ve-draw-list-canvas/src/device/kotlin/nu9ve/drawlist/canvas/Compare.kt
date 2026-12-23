package nu9ve.drawlist.canvas

import android.graphics.Bitmap
import kotlin.math.abs

/** The two measures of the contract (§8). */
internal class Closeness(val different: Double, val ssim: Double)

/** RGBA of an image, premultiplied. */
internal class Pixels(private val width: Int, private val height: Int, private val bytes: ByteArray) {
    private fun level(at: Int): Int = bytes[at].toInt() and 255

    fun compare(other: Pixels): Closeness {
        var painted = 0
        var different = 0
        for (i in bytes.indices step 4) {
            val alpha = level(i + 3)
            val hers = other.level(i + 3)
            if (alpha == 0 && hers == 0) continue
            painted++
            val isFar = (i until i + 3).any {
                val gap = level(it) - other.level(it)
                // On black, on white.
                abs(gap) > 32 || abs(gap - alpha + hers) > 32
            }
            if (isFar) different++
        }
        return Closeness(if (painted == 0) 0.0 else different.toDouble() / painted, ssim(light(), other.light()))
    }

    /** Luminance on white. */
    private fun light() = DoubleArray(bytes.size / 4) {
        val i = it * 4
        0.299 * level(i) + 0.587 * level(i + 1) + 0.114 * level(i + 2) + 255 - level(i + 3)
    }

    private fun ssim(one: DoubleArray, two: DoubleArray): Double {
        var total = 0.0
        var windows = 0
        for (top in 0..height - 8 step 4) {
            for (left in 0..width - 8 step 4) {
                val value = window(one, two, top, left) ?: continue
                total += value
                windows++
            }
        }
        return if (windows == 0) 1.0 else total / windows
    }

    /** Null where both are the same white. */
    private fun window(one: DoubleArray, two: DoubleArray, top: Int, left: Int): Double? {
        var a = 0.0
        var b = 0.0
        var aa = 0.0
        var bb = 0.0
        var ab = 0.0
        var isBlank = true
        for (y in top until top + 8) {
            for (x in left until left + 8) {
                val p = one[y * width + x]
                val q = two[y * width + x]
                if (p < 254.999 || q < 254.999) isBlank = false
                a += p
                b += q
                aa += p * p
                bb += q * q
                ab += p * q
            }
        }
        if (isBlank) return null
        a /= 64
        b /= 64
        val spread = aa / 64 - a * a + bb / 64 - b * b
        return (2 * a * b + 6.5025) * (2 * (ab / 64 - a * b) + 58.5225) / ((a * a + b * b + 6.5025) * (spread + 58.5225))
    }

    companion object {
        fun of(bitmap: Bitmap): Pixels {
            val bytes = java.nio.ByteBuffer.allocate(bitmap.width * bitmap.height * 4)
            check(bitmap.rowBytes == bitmap.width * 4 && bitmap.config == Bitmap.Config.ARGB_8888)
            bitmap.copyPixelsToBuffer(bytes)
            return Pixels(bitmap.width, bitmap.height, bytes.array())
        }
    }
}
