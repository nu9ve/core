package nu9ve.transcript

import java.io.File
import nu9ve.json.JsonValue
import nu9ve.json.parseJson
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** nu9ve-transcript-v1 against data/transcript-examples-v1.json: the same cases as the reference. */
class ExamplesTest {
    private val examples = parseJson(File(System.getProperty("nu9ve.data"), "transcript-examples-v1.json").readBytes())

    private fun cases(key: String) = examples[key]!!.arrayValue!!

    private fun JsonValue.text(key: String) = this[key]!!.stringValue!!

    @Test
    fun everyDocumentGetsItsProblem() {
        for (case in cases("records")) {
            val pad = case["pad"]!!.numberValue!!.long!!.toInt()
            val text = case.text("text").replace("@PAD@", "a".repeat(pad))
            assertEquals(case.text("name"), case["problem"]?.stringValue, Transcript.problem(text.toByteArray()))
        }
    }

    @Test
    fun theNormalFormIsTheOneOfTheExamples() {
        for (case in cases("normals")) {
            val name = case.text("name")
            val input = parseJson(case.text("input"))
            assertNull(name, Transcript.shapeProblem(input))
            val output = Transcript.normalize(input)
            assertTrue("$name: $output", Transcript.sameValue(output, case["output"]!!))
            assertNull(name, Transcript.problem(output))
        }
    }

    @Test
    fun captionLinesAndTheirViewMatchTheExamples() {
        for (case in cases("captions")) {
            val problem = Transcript.captionProblem(case.text("text").toByteArray())
            assertEquals(case.text("name"), case["problem"]?.stringValue, problem)
        }
        for (case in cases("views")) {
            val view = CaptionsView()
            case["lines"]!!.arrayValue!!.forEach { view.read(it.stringValue!!.toByteArray()) }
            val expected = case["view"]!!
            assertEquals(case.text("name"), expected["finals"]!!.arrayValue!!.map { it.stringValue }, view.finalTexts)
            assertEquals(case.text("name"), expected["partial"]?.stringValue, view.partial)
        }
    }

    @Test
    fun cleanTrimsOnlyWhiteSpace() {
        assertEquals("U+200B is not White_Space", "hola\u200B", Transcript.clean("\u3000 hola\u200B "))
        assertEquals("a\tb\nc", Transcript.clean("a\tb\nc", allowLines = true))
        assertEquals("a b c", Transcript.clean("a\tb\nc"))
    }
}
