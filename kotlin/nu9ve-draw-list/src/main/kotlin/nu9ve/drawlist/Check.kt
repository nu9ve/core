package nu9ve.drawlist

import nu9ve.drawlist.DrawList.Problem

/** What a player checks before painting anything (§7). */
internal class Check(private val values: FloatArray) {
    var paths = 0
        private set
    var gradients = 0
        private set
    private var clips = 0
    private val saved = ArrayDeque<Int>()

    /** Throws the first problem. */
    fun run() {
        var at = 0
        while (true) {
            if (at >= values.size) fail(Problem.Truncated, at)
            val order = whole(values[at], 0, Order.ALPHA)
            if (order < 0) fail(Problem.UnknownCode, at)
            val size = size(order, at)
            if (at + size > values.size) fail(Problem.Truncated, at)
            for (k in at until at + size) if (!values[k].isFinite()) fail(Problem.BadValue, at)
            if (order == Order.END) {
                if (saved.isNotEmpty()) fail(Problem.Unbalanced, at)
                if (at + 1 != values.size) fail(Problem.Trailing, at + 1)
                return
            }
            if (!isGood(order, at, at + size)) fail(Problem.BadValue, at)
            at += size
        }
    }

    private fun size(order: Int, at: Int): Int {
        val countAt = Order.countAt(order)
        if (countAt == 0) return Order.fixed(order)
        if (at + countAt >= values.size) fail(Problem.Truncated, at)
        val least = if (order == Order.LINEAR || order == Order.RADIAL) 1 else 0
        val count = whole(values[at + countAt], least, 1 shl 24)
        if (count < 0 || (order == Order.DASH && count % 2 != 0)) fail(Problem.BadValue, at)
        return Order.head(order) + Order.each(order) * count
    }

    private fun isGood(order: Int, at: Int, end: Int): Boolean = when (order) {
        Order.SAVE -> {
            saved.addLast(clips)
            true
        }
        Order.RESTORE -> {
            clips = saved.removeLastOrNull() ?: fail(Problem.Unbalanced, at)
            true
        }
        Order.TRANSFORM ->
            values[at + 1].toDouble() * values[at + 4] - values[at + 2].toDouble() * values[at + 3] != 0.0
        Order.PATH -> {
            paths++
            isPath(at + 2, end)
        }
        Order.LINEAR -> {
            gradients++
            areStops(at + 6, end)
        }
        Order.RADIAL -> {
            gradients++
            areStops(at + 8, end) && values[at + 3] >= 0 && values[at + 6] >= 0
        }
        Order.LINE ->
            values[at + 1] > 0 && whole(values[at + 2], 0, 2) >= 0 && whole(values[at + 3], 0, 2) >= 0 && values[at + 4] > 0
        Order.DASH -> areDashes(at + 3, end)
        Order.ALPHA -> values[at + 1] in 0f..1f
        else -> paints(order, at, end)
    }

    /** The orders that use a path. */
    private fun paints(order: Int, at: Int, end: Int): Boolean {
        if (whole(values[at + 1], 0, paths - 1) < 0) fail(Problem.UnknownPath, at)
        val shades = order == Order.FILL_GRADIENT || order == Order.STROKE_GRADIENT
        if (shades && whole(values[at + 2], 0, gradients - 1) < 0) fail(Problem.UnknownGradient, at)
        if ((order == Order.FILL || order == Order.STROKE) && !isColor(at + 2)) return false
        val hasRule = order == Order.CLIP || order == Order.FILL || order == Order.FILL_GRADIENT
        if (hasRule && whole(values[end - 1], 0, 1) < 0) return false
        if (order == Order.CLIP && ++clips > DrawList.MAX_CLIPS) fail(Problem.TooDeep, at)
        return true
    }

    private fun isColor(at: Int): Boolean = whole(values[at], 0, 0xFFFFFF) >= 0 && values[at + 1] in 0f..1f

    private fun isPath(from: Int, end: Int): Boolean {
        var k = from
        while (k < end) {
            val segment = whole(values[k], Segment.MOVE, Segment.CLOSE)
            if (segment < 0 || (k == from && segment != Segment.MOVE)) return false
            k += Segment.size(segment)
        }
        return k == end
    }

    private fun areStops(from: Int, end: Int): Boolean {
        var last = 0f
        for (k in from until end step 3) {
            if (values[k] < last || values[k] > 1 || !isColor(k + 1)) return false
            last = values[k]
        }
        return true
    }

    private fun areDashes(from: Int, end: Int): Boolean {
        var longest = 0f
        for (k in from until end) {
            if (values[k] < 0) return false
            longest = maxOf(longest, values[k])
        }
        return from == end || longest > 0
    }

    /** The whole number in [value], or -1 if it is not one between [least] and [most]. */
    private fun whole(value: Float, least: Int, most: Int): Int {
        // A NaN fails every comparison.
        if (!(value >= least && value <= most)) return -1
        val number = value.toInt()
        return if (number.toFloat() == value) number else -1
    }

    private fun fail(problem: Problem, at: Int): Nothing = throw DrawList.Rejected(problem, at)
}
