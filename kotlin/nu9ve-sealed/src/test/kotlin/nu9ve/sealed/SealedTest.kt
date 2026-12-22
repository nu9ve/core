package nu9ve.sealed

import java.io.File
import java.util.Base64
import nu9ve.json.JsonValue
import nu9ve.json.hexString
import nu9ve.json.jsonObject
import nu9ve.json.parseJson
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class SealedTest {
    private val examples = parseJson(File(System.getProperty("nu9ve.data"), "sealed-examples-v1.json").readBytes())
    private val keys = cases("keys").associate { (it.text("keyring") to it.long("epoch")) to it.bytes("key") }

    private fun cases(name: String) = examples[name]!!.arrayValue!!.also { assertTrue(name, it.isNotEmpty()) }

    private fun JsonValue.text(name: String) = this[name]!!.stringValue!!

    private fun JsonValue.long(name: String) = this[name]!!.numberValue!!.long!!

    private fun JsonValue.bytes(name: String): ByteArray = Base64.getUrlDecoder().decode(text(name))

    private fun open(sealed: ByteArray) = Sealed.open(sealed) { keyring, epoch -> keys[keyring to epoch] }

    @Test
    fun opensAndSealsTheSameBytes() {
        for (case in cases("valid")) {
            val name = case.text("name")
            val sealed = case.bytes("sealed")
            val opened = open(sealed)
            assertArrayEquals(name, case.bytes("plaintext"), opened.plaintext)
            assertEquals(name, case.text("object_id"), Sealed.objectId(sealed))
            val header = Sealed.header(sealed)
            val expected = case["header"]!!
            assertEquals(name, expected.text("keyring"), header.keyring)
            assertEquals(name, expected.long("epoch"), header.epoch)
            assertEquals(name, expected.long("chunk"), header.chunk.toLong())
            assertArrayEquals(name, expected.bytes("salt"), header.salt)
            val key = keys.getValue(header.keyring to header.epoch)
            val again =
                Sealed.seal(opened.plaintext, key, header.keyring, header.epoch, header.chunk, case.bytes("salt"))
            assertArrayEquals(name, sealed, again)
        }
    }

    @Test
    fun saysTheFirstProblem() {
        for (case in cases("invalid")) {
            val name = case.text("name")
            val problem = assertThrows(name, SealedException::class.java) { open(case.bytes("sealed")) }
            assertEquals(name, case.text("problem"), problem.problem.code)
        }
    }

    @Test
    fun everyObjectHasItsOwnSalt() {
        val (id, key) = keys.entries.first()
        val plain = jsonObject("a" to 1).toString().toByteArray()
        val one = Sealed.seal(plain, key, id.first, id.second)
        val two = Sealed.seal(plain, key, id.first, id.second)
        assertFalse(one.contentEquals(two))
        assertArrayEquals(plain, open(one).plaintext)
        assertArrayEquals(plain, open(two).plaintext)
    }

    /** RFC 5869, cases 1 and 3. */
    @Test
    fun hkdf() {
        val key = ByteArray(22) { 0x0b }
        val salt = ByteArray(13) { it.toByte() }
        val info = ByteArray(10) { (0xf0 + it).toByte() }
        assertEquals(
            "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865",
            hexString(Hkdf.derive(key, salt, info, 42)),
        )
        assertEquals(
            "8da4e775a563c18f715f802a063c5a31b8a11f5c5ee1879ec3454e5f3c738d2d9d201395faa4b61a96c8",
            hexString(Hkdf.derive(key, ByteArray(0), ByteArray(0), 42)),
        )
    }
}
