package nu9ve.sealed

import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/** HKDF with SHA-256 (RFC 5869), which Java 17 and Android 12 don't bring. */
object Hkdf {
    private const val SIZE = 32

    fun derive(key: ByteArray, salt: ByteArray, info: ByteArray, size: Int = SIZE): ByteArray =
        expand(extract(salt, key), info, size)

    /** An empty [salt] is a block of zeros, as the RFC says. */
    fun extract(salt: ByteArray, key: ByteArray): ByteArray = hmac(if (salt.isEmpty()) ByteArray(SIZE) else salt, key)

    fun expand(secret: ByteArray, info: ByteArray, size: Int): ByteArray {
        require(size in 1..255 * SIZE) { "HKDF gives 1 to ${255 * SIZE} bytes" }
        var out = ByteArray(0)
        var block = ByteArray(0)
        var round = 1
        while (out.size < size) {
            block = hmac(secret, block + info + round.toByte())
            out += block
            round += 1
        }
        return out.copyOf(size)
    }

    fun hmac(key: ByteArray, bytes: ByteArray): ByteArray =
        Mac.getInstance("HmacSHA256").run {
            init(SecretKeySpec(key, "HmacSHA256"))
            doFinal(bytes)
        }
}
