package nu9ve.drawlist

/**
 * A drawing of nu9ve-draw-list-v1, already checked: whoever paints it meets no surprises halfway.
 *
 * `nu9ve-draw-list-canvas` paints it on Android.
 */
class DrawList private constructor(
    /** The numbers of the list, its end included. Nobody writes on them after the check. */
    val values: FloatArray,
    /** How many paths and gradients it numbers. */
    val pathCount: Int,
    val gradientCount: Int
) {
    /** Why a list is rejected (§7). */
    enum class Problem(val code: String) {
        UnknownCode("unknown_code"),
        Truncated("truncated"),
        BadValue("bad_value"),
        UnknownPath("unknown_path"),
        UnknownGradient("unknown_gradient"),
        Unbalanced("unbalanced"),
        TooDeep("too_deep"),
        Trailing("trailing")
    }

    /** A list that is not painted. [position] is where the code of the first bad order is. */
    class Rejected(val problem: Problem, val position: Int) :
        IllegalArgumentException("draw list: ${problem.code} at $position")

    companion object {
        /** Clips a list may have at once (§2). */
        const val MAX_CLIPS = 7

        /** Checks the whole list and keeps it, without copying: [values] is no longer the caller's. */
        @Throws(Rejected::class)
        fun of(values: FloatArray): DrawList {
            val check = Check(values)
            check.run()
            return DrawList(values, check.paths, check.gradients)
        }
    }
}

/** The codes of the list (§2). */
object Order {
    const val END = 0
    const val SAVE = 1
    const val RESTORE = 2
    const val CLIP = 3
    const val TRANSFORM = 4
    const val PATH = 5
    const val LINEAR = 6
    const val RADIAL = 7
    const val FILL = 8
    const val FILL_GRADIENT = 9
    const val STROKE = 10
    const val STROKE_GRADIENT = 11
    const val LINE = 12
    const val DASH = 13
    const val ALPHA = 14

    /** Values that the order at [at] of a checked list takes, its code included. */
    fun size(values: FloatArray, at: Int): Int = when (val order = values[at].toInt()) {
        PATH, LINEAR, RADIAL, DASH -> head(order) + each(order) * values[at + countAt(order)].toInt()
        else -> fixed(order)
    }

    internal fun fixed(order: Int): Int = when (order) {
        END, SAVE, RESTORE -> 1
        ALPHA -> 2
        CLIP, STROKE_GRADIENT -> 3
        FILL_GRADIENT, STROKE -> 4
        FILL, LINE -> 5
        TRANSFORM -> 7
        else -> 0
    }

    /** Where the count of an order is, or 0 if its size does not depend on one. */
    internal fun countAt(order: Int): Int = when (order) {
        PATH -> 1
        DASH -> 2
        LINEAR -> 5
        RADIAL -> 7
        else -> 0
    }

    /** How many values each counted thing takes. */
    internal fun each(order: Int): Int = if (order == LINEAR || order == RADIAL) 3 else 1

    /** How many values come before the counted ones. */
    internal fun head(order: Int): Int = countAt(order) + 1
}

/** The codes of a path (§3). */
object Segment {
    const val MOVE = 0
    const val LINE = 1
    const val QUAD = 2
    const val CUBIC = 3
    const val CLOSE = 4

    /** Values it takes, its code included. */
    fun size(segment: Int): Int = when (segment) {
        MOVE, LINE -> 3
        QUAD -> 5
        CUBIC -> 7
        else -> 1
    }
}
