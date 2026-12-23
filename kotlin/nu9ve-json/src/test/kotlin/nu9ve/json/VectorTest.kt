package nu9ve.json

import java.io.File
import java.util.UUID
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** data/json-vectors-v1.json, written by CPython's json module: the reader and the writer against the oracle. */
class VectorTest {
    // The files themselves are read with the reader under test.
    private fun load(name: String) = parseJson(File(System.getProperty("nu9ve.data"), name).readBytes())

    private val root = load("json-vectors-v1.json")

    private fun cases(key: String) = root[key]!!.arrayValue!!

    private fun JsonValue.text(key: String) = this[key]!!.stringValue!!

    @Test
    fun vectorsAreTheContractsOwn() {
        assertEquals("nu9ve-json-v1", root.text("contract"))
        assertEquals(listOf(54, 6, 3, 5), listOf("accepted", "rejected", "limits", "uuid5").map { cases(it).size })
    }

    @Test
    fun canonicalBytesAndDigestsMatchTheOracle() {
        // The limits are where the Rust crate differs from Python (§8); this reader does not.
        for (case in cases("accepted") + cases("limits")) {
            val name = case.text("name")
            val value = parseJson(case.text("input"))
            assertEquals(name, case.text("canonical"), value.canonicalText)
            assertEquals(name, case.text("digest"), value.digest)
            assertEquals("$name read back", value, parseJson(value.canonicalBytes))
        }
    }

    @Test
    fun rejectedInputsNeverReachCanonicalBytes() {
        for (case in cases("rejected")) {
            assertThrows(case.text("name"), JsonParseException::class.java) { parseJson(case.text("input")) }
        }
    }

    @Test
    fun idsMatchTheOracle() {
        for (case in cases("uuid5")) {
            assertEquals(case.text("uuid"), uuid5(UUID.fromString(case.text("namespace")), case.text("name")))
        }
        val content = root["content_id"]!!
        assertEquals(content.text("digest"), content["value"]!!.digest)
        assertEquals(content.text("uuid"), contentId(content["value"]!!))
    }

    @Test
    fun envelopesAreTheTwoDocumentedShapes() {
        fun expected(name: String) = cases("accepted").first { it.text("name") == name }.text("canonical")
        val ok = okEnvelope(json(7), jsonObject("items" to jsonArray(), "total" to 0))
        assertEquals(expected("envelope_ok"), ok.canonicalText)
        val error = errorEnvelope(JsonNull, CodedException("read_only", "No se puede escribir."))
        assertEquals(expected("envelope_error"), error.canonicalText)
    }

    /** data/py-vectors-v1.json: CPython's own `repr` of doubles given by their bits. */
    @Test
    fun floatsFollowPythonRepr() {
        val cases = load("py-vectors-v1.json")["float"]!!["repr"]!!.arrayValue!!
        assertTrue(cases.isNotEmpty())
        for (case in cases) {
            val value = Double.fromBits(case.text("bits").toULong(16).toLong())
            if (value.isNaN() || value.isInfinite()) continue
            assertEquals(case.text("bits"), case.text("repr"), pythonFloatRepr(value))
        }
    }
}
