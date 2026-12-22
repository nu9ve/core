package nu9ve.json

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class JsonTest {
    @Test
    fun valuesBuiltInKotlinWriteCanonically() {
        val value = jsonObject("b" to listOf(1, 2.0, "ñ"), "a" to mapOf("z" to null, "y" to true), "Á" to "x")
        assertEquals("""{"a":{"y":true,"z":null},"b":[1,2.0,"ñ"],"Á":"x"}""", value.canonicalText)
        assertEquals("-9223372036854775808", json(Long.MIN_VALUE).canonicalText)
        assertNull(JsonNumber.of(Double.NaN))
        assertThrows(IllegalArgumentException::class.java) { json(Double.POSITIVE_INFINITY) }
        assertThrows(IllegalArgumentException::class.java) { json("\uD800") }
    }

    @Test
    fun stringsUsePythonEscapes() {
        val value = json("a\"b\\c\n\r\t\b\u000C\u0001\u001f/\u007f\u2028é😀")
        assertEquals("\"a\\\"b\\\\c\\n\\r\\t\\b\\f\\u0001\\u001f/\u007f\u2028é😀\"", value.canonicalText)
    }

    @Test
    fun keysAreNotNormalizedAndTheLastOfTwoWins() {
        val value = parseJson("{\"\u00e9\": 1, \"e\u0301\": 2}")
        assertEquals("{\"e\u0301\":2,\"\u00e9\":1}", value.canonicalText)
        val changed = jsonObject("a" to 1, "b" to 2).with("a", json(3))
        assertEquals(listOf("a", "b"), changed.keys.toList())
        assertEquals(setOf("b"), changed.without("a").keys)
    }

    @Test
    fun numbersKeepTheirKind() {
        assertNotEquals(parseJson("1"), parseJson("1.0"))
        assertNotEquals(parseJson("-0.0"), parseJson("0.0"))
        assertEquals("0.0", parseJson("1e-400").canonicalText)
        assertNull(parseJson("123456789012345678901234567890").numberValue!!.long)
        assertNull(JsonNumber.ofInteger("007"))
        // Where Double.toString of some systems writes one digit too many, and the nearest one does not read back.
        assertEquals("2e+23", pythonFloatRepr(2.0E23))
        assertEquals("5.684341886080802e-14", pythonFloatRepr(1.0 / (1L shl 44)))
        assertEquals("5e-324", pythonFloatRepr(Double.MIN_VALUE))
    }

    @Test
    fun theReaderRejectsWhatIsNotJson() {
        val bad = listOf(
            "", " ", "[1,]", "{\"a\":1,}", "[01]", "[1.]", "[.5]", "[+1]", "[1e]", "\"\u0001\"", "\"\\x\"", "nul",
            "[1] 2", "\uFEFF[]", "[NaN]", "[-Infinity]", "[1E400]", "[-1e400]", "\"\\ud800\\u0041\"", "\"\\udfff\"",
            "{1:2}", "'a'", "[1", "\"a", "[\u0000]", "[" + "1".repeat(4301) + "]", "[".repeat(130) + "]".repeat(130),
        )
        for (text in bad) assertThrows(text.take(40), JsonParseException::class.java) { parseJson(text) }
        assertNull(parseJsonOrNull(byteArrayOf(0x22, 0xFF.toByte(), 0x22)))
        parseJson("[".repeat(128) + "]".repeat(128))
        parseJson("[" + "1".repeat(4300) + "]")
    }

    @Test
    fun hashesAndIds() {
        assertEquals("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", sha256Hex("abc".toByteArray()))
        assertTrue(Regex("[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}").matches(uid()))
    }
}
