package nu9ve.words

import java.io.File
import java.text.Normalizer
import nu9ve.json.JsonValue
import nu9ve.json.hexString
import nu9ve.json.parseJson
import nu9ve.json.sha256Hex
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class WordsTest {
    private val examples = parseJson(File(System.getProperty("nu9ve.data"), "words-examples-v1.json").readBytes())

    private fun cases(name: String) = examples[name]!!.arrayValue!!.also { assertTrue(name, it.isNotEmpty()) }

    private fun JsonValue.text(name: String) = this[name]!!.stringValue!!

    private fun JsonValue.words() = this["words"]!!.arrayValue!!.map { it.stringValue!! }

    private fun bytes(hex: String) = hex.chunked(2).map { it.toInt(16).toByte() }.toByteArray()

    @Test
    fun theListIsTheOneOfTheContract() {
        assertEquals(2048, Words.list.size)
        assertTrue(Words.list.all { Normalizer.isNormalized(it, Normalizer.Form.NFC) })
        val file = Words.list.joinToString("") { "$it\n" }.toByteArray()
        assertEquals(examples.text("list_sha256"), sha256Hex(file))
    }

    @Test
    fun keysGiveTheirWordsAndComeBack() {
        for (case in cases("keys")) {
            val key = bytes(case.text("hex"))
            assertEquals(case.words(), Words.words(key))
            assertEquals(case.text("hex"), hexString(Words.key(case.words().joinToString(" "))))
        }
        for (size in listOf(0, 15, 17, 18, 33, 36)) assertNull(Words.words(ByteArray(size)))
    }

    @Test
    fun readsWhatAPersonWrites() {
        for (case in cases("readable")) {
            assertEquals(case.text("name"), case.text("hex"), hexString(Words.key(case.text("text"))))
        }
    }

    @Test
    fun saysTheFirstProblem() {
        for (case in cases("unreadable")) {
            val name = case.text("name")
            val problem = assertThrows(name, WordsException::class.java) { Words.key(case.text("text")) }
            assertEquals(name, case.text("problem"), problem.code)
            val position = (problem as? WordsException.UnknownWord)?.position?.toLong()
            assertEquals(name, case["position"]?.numberValue?.long, position)
        }
    }

    @Test
    fun fingerprints() {
        for (case in cases("fingerprints")) assertEquals(case.words(), Words.fingerprint(bytes(case.text("hex"))))
    }
}
