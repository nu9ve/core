package nu9ve.json

import java.security.MessageDigest
import java.util.UUID

internal const val HEX = "0123456789abcdef"

/** Lowercase hex of bytes. */
fun hexString(bytes: ByteArray): String = buildString(bytes.size * 2) {
    for (byte in bytes) {
        val b = byte.toInt() and 0xFF
        append(HEX[b shr 4]).append(HEX[b and 0xF])
    }
}

/**
 * SHA-256 of any bytes in lowercase hex. For bytes that are not a canonical value (a schema file, a text already
 * written); that is not a digest of the suite (contract §6).
 */
fun sha256Hex(bytes: ByteArray): String = hexString(MessageDigest.getInstance("SHA-256").digest(bytes))

/** Python's `uuid.NAMESPACE_URL`, the suite's namespace (contract §7). */
val NAMESPACE_URL: UUID = UUID.fromString("6ba7b811-9dad-11d1-80b4-00c04fd430c8")

/** Python's `str(uuid.uuid5(namespace, name))`: SHA-1 of the namespace and the name in UTF-8, lowercase. */
fun uuid5(namespace: UUID, name: String): String {
    val sha = MessageDigest.getInstance("SHA-1")
    for (part in longArrayOf(namespace.mostSignificantBits, namespace.leastSignificantBits)) {
        for (shift in 56 downTo 0 step 8) sha.update((part ushr shift).toByte())
    }
    val bytes = sha.digest(name.toByteArray(Charsets.UTF_8)).copyOf(16)
    bytes[6] = ((bytes[6].toInt() and 0x0F) or 0x50).toByte()
    bytes[8] = ((bytes[8].toInt() and 0x3F) or 0x80).toByte()
    val hex = hexString(bytes)
    return listOf(hex.substring(0, 8), hex.substring(8, 12), hex.substring(12, 16), hex.substring(16, 20), hex.substring(20))
        .joinToString("-")
}

/** The content id of a value: its UUID 5 in [NAMESPACE_URL] of its digest (contract §7). */
fun contentId(value: JsonValue): String = uuid5(NAMESPACE_URL, value.digest)

/** A random UUID version 4, RFC 4122 variant, lowercase with dashes (contract §7). */
fun uid(): String = UUID.randomUUID().toString()
