package nu9ve.drawlist

import java.io.File
import kotlin.math.abs
import nu9ve.json.JsonNumber
import nu9ve.json.JsonValue
import nu9ve.json.parseJson
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** nu9ve-draw-list-v1 against its examples. Their images are for whoever paints: scripts/check-android.sh. */
class DrawListTest {
    private val examples = parseJson(File(System.getProperty("nu9ve.data"), "draw-list-examples-v1.json").readBytes())

    private fun cases(name: String) = examples[name]!!.arrayValue!!.also { assertTrue(name, it.isNotEmpty()) }

    private fun JsonValue.text(name: String) = this[name]!!.stringValue!!

    private fun JsonValue.list() =
        this["list"]!!.arrayValue!!.map { (it as JsonNumber).text.toDouble().toFloat() }.toFloatArray()

    private fun rejected(vararg values: Float): DrawList.Rejected =
        assertThrows(DrawList.Rejected::class.java) { DrawList.of(values) }

    @Test
    fun acceptsTheGoodOnes() {
        for (example in cases("valid")) {
            val values = example.list()
            val list = DrawList.of(values)
            val orders = orders(values)
            assertEquals(example.text("name"), orders.count { it == Order.PATH }, list.pathCount)
            assertEquals(orders.count { it == Order.LINEAR || it == Order.RADIAL }, list.gradientCount)
        }
    }

    private fun orders(values: FloatArray): List<Int> = buildList {
        var at = 0
        while (at < values.size) {
            add(values[at].toInt())
            at += Order.size(values, at)
        }
    }

    @Test
    fun rejectsTheBadOnesWithTheirProblem() {
        for (example in cases("invalid")) {
            val name = example.text("name")
            val problem = rejected(*example.list())
            assertEquals(name, example.text("problem"), problem.problem.code)
            assertEquals(name, example["position"]!!.let { (it as JsonNumber).text.toInt() }, problem.position)
        }
    }

    /** JSON cannot write them, so they are not in the examples. */
    @Test
    fun rejectsNumbersThatAreNotFinite() {
        for (bad in listOf(Float.NaN, Float.POSITIVE_INFINITY, Float.NEGATIVE_INFINITY)) {
            assertEquals(DrawList.Problem.BadValue, rejected(4f, 1f, 0f, 0f, 1f, bad, 0f, 0f).problem)
            assertEquals(DrawList.Problem.UnknownCode, rejected(bad, 0f).problem)
            assertEquals(DrawList.Problem.BadValue, rejected(5f, bad, 0f).problem)
        }
    }

    // Stops for an API that premultiplies

    private fun linear(vararg stops: Float) = floatArrayOf(6f, 0f, 0f, 1f, 0f, stops.size / 3f, *stops)

    @Test
    fun addsStopsOnlyWhereColorAndAlphaChange() {
        val red = 0xFF0000.toFloat()
        assertEquals(2, Stops.of(linear(0f, red, 1f, 1f, 255f, 1f), 0).colors.size)
        assertEquals(2, Stops.of(linear(0f, red, 1f, 1f, red, 0f), 0).colors.size)
        val both = Stops.of(linear(0f, red, 0f, 0.5f, 255f, 1f, 1f, red, 1f), 0)
        assertEquals(10, both.colors.size)
        assertEquals(both.positions.sorted(), both.positions.toList())
        // Half way from a transparent red to an opaque blue there is a purple at half alpha (§4).
        assertEquals(0x80800080.toInt(), Stops.of(linear(0f, red, 0f, 1f, 255f, 1f), 0).colors[4])
    }

    @Test
    fun aCutAndASingleStopStayAsTheyAre() {
        val cut = Stops.of(linear(0f, 0f, 1f, 0.5f, 255f, 1f, 0.5f, 65280f, 0f, 1f, 65280f, 0f), 0)
        assertArrayEquals(floatArrayOf(0f, 0.5f, 0.5f, 1f), cut.positions, 0f)
        val one = Stops.of(linear(0.3f, 255f, 1f), 0)
        assertArrayEquals(intArrayOf(0xFF0000FF.toInt(), 0xFF0000FF.toInt()), one.colors)
    }

    @Test
    fun premultipliedTheyFollowTheCurveOfTheList() {
        val stops = Stops.of(linear(0f, 0xFFFFFF.toFloat(), 0f, 1f, 0f, 1f), 0)
        for (n in 0..100) {
            val t = n / 100f
            val i = stops.positions.indexOfLast { it <= t }.coerceAtMost(stops.positions.size - 2)
            val part = (t - stops.positions[i]) / (stops.positions[i + 1] - stops.positions[i])
            fun red(k: Int) = (stops.colors[k] shr 16 and 255) * (stops.colors[k] ushr 24) / 255f
            val drawn = red(i) + (red(i + 1) - red(i)) * part
            // White to black as it appears: 255 × (1 − t) × t.
            assertTrue("$t", abs(drawn - 255 * (1 - t) * t) < 2)
        }
    }
}
