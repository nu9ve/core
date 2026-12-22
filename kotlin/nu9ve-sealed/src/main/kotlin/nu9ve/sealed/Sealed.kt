package nu9ve.sealed

import java.io.ByteArrayOutputStream
import java.security.GeneralSecurityException
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec
import nu9ve.json.canonicalBytes
import nu9ve.json.jsonObject
import nu9ve.json.parseJsonOrNull
import nu9ve.json.sha256Hex

/** nu9ve-sealed-v1 §5: what a reader says, in this order. */
enum class SealedProblem(val code: String) {
    BAD_MAGIC("bad_magic"),
    BAD_HEADER("bad_header"),
    UNKNOWN_KEY("unknown_key"),
    TRUNCATED("truncated"),
    CANNOT_OPEN("cannot_open"),
}

class SealedException(val problem: SealedProblem) : Exception(problem.code)

/**
 * nu9ve-sealed-v1: bytes encrypted and authenticated with a keyring's 32-byte key, by chunks of AES-256-GCM. The
 * reference is `scripts/sealed-examples.py`. This side holds the object whole in memory: it is for small objects.
 */
object Sealed {
    /** §1: the header of an object. */
    class Header(val keyring: String, val epoch: Long, val chunk: Int, val salt: ByteArray)

    class Opened(val header: Header, val plaintext: ByteArray)

    private class Parsed(val header: Header, val bytes: ByteArray, val start: Int)

    private val MAGIC = "N9S1".toByteArray()
    private val INFO = "nu9ve-sealed/1".toByteArray()
    private val FIELDS = setOf("alg", "chunk", "epoch", "keyring", "salt", "v")
    private val KEYRING = Regex("[A-Za-z0-9._-]{1,64}")
    private const val ALGORITHM = "AES-256-GCM"
    private const val MAX_HEADER = 4096
    private const val MAX_SAFE = (1L shl 53) - 1
    private const val TAG = 16
    private const val KEY = 32

    /** §4: the SHA-256 of all the bytes, in lowercase hexadecimal. */
    fun objectId(sealed: ByteArray): String = sha256Hex(sealed)

    /**
     * §1 to §3: [plaintext] sealed with [key] (32 bytes) of [keyring] at [epoch]. Leave [salt] null for a new random
     * one, as a writer must. [chunk] is a power of two from 1024 to 1048576.
     */
    fun seal(
        plaintext: ByteArray,
        key: ByteArray,
        keyring: String,
        epoch: Long,
        chunk: Int = 65536,
        salt: ByteArray? = null,
    ): ByteArray {
        require(key.size == KEY) { "A key is 32 bytes" }
        require(KEYRING.matches(keyring) && epoch in 1..MAX_SAFE) { "Keyring or epoch out of §1" }
        require(isChunk(chunk.toLong())) { "Chunk out of §1" }
        val used = salt ?: ByteArray(KEY).also(SecureRandom()::nextBytes)
        require(used.size == KEY) { "A salt is 32 bytes" }
        val header = jsonObject(
            "alg" to ALGORITHM,
            "chunk" to chunk,
            "epoch" to epoch,
            "keyring" to keyring,
            "salt" to base64url(used),
            "v" to 1,
        ).canonicalBytes
        val secret = objectKey(key, header, used)
        val out = ByteArrayOutputStream(plaintext.size + header.size + 64)
        out.write(MAGIC)
        for (shift in 24 downTo 0 step 8) out.write(header.size ushr shift)
        out.write(header)
        // Even nothing takes one chunk, the last.
        val pieces = maxOf(1, (plaintext.size + chunk - 1) / chunk)
        for (index in 0 until pieces) {
            val start = index * chunk
            val size = minOf(chunk, plaintext.size - start)
            out.write(cipher(Cipher.ENCRYPT_MODE, secret, index, index == pieces - 1).doFinal(plaintext, start, size))
        }
        return out.toByteArray()
    }

    /** §1 and §5: the header of a sealed object, without opening it. */
    fun header(sealed: ByteArray): Header = parse(sealed).header

    /**
     * §3 and §5: opens a sealed object with the key [keys] gives for its keyring and epoch, null when there is none.
     * Throws [SealedException] with the first problem of §5.
     */
    fun open(sealed: ByteArray, keys: (keyring: String, epoch: Long) -> ByteArray?): Opened {
        val parsed = parse(sealed)
        val header = parsed.header
        val key = keys(header.keyring, header.epoch) ?: throw SealedException(SealedProblem.UNKNOWN_KEY)
        val secret = objectKey(key, parsed.bytes, header.salt)
        val block = header.chunk + TAG
        val out = ByteArrayOutputStream(sealed.size)
        var at = parsed.start
        var index = 0
        do {
            val rest = sealed.size - at
            if (rest < TAG) throw SealedException(SealedProblem.TRUNCATED)
            val last = rest <= block
            val size = if (last) rest else block
            val plain = try {
                cipher(Cipher.DECRYPT_MODE, secret, index, last).doFinal(sealed, at, size)
            } catch (_: GeneralSecurityException) {
                throw SealedException(SealedProblem.CANNOT_OPEN)
            }
            if (last && index > 0 && plain.isEmpty()) throw SealedException(SealedProblem.CANNOT_OPEN)
            out.write(plain)
            at += size
            index += 1
        } while (at < sealed.size)
        return Opened(header, out.toByteArray())
    }

    private fun parse(sealed: ByteArray): Parsed {
        if (sealed.size < 4 || !sealed.copyOf(4).contentEquals(MAGIC)) throw SealedException(SealedProblem.BAD_MAGIC)
        return parseHeader(sealed) ?: throw SealedException(SealedProblem.BAD_HEADER)
    }

    private fun parseHeader(sealed: ByteArray): Parsed? {
        if (sealed.size < 8) return null
        val size = (4 until 8).fold(0L) { value, at -> (value shl 8) or (sealed[at].toLong() and 0xff) }
        if (size !in 1..MAX_HEADER || sealed.size < 8 + size) return null
        val start = 8 + size.toInt()
        val raw = sealed.copyOfRange(8, start)
        val value = parseJsonOrNull(raw)?.objectValue ?: return null
        if (value.keys != FIELDS || !value.canonicalBytes.contentEquals(raw)) return null
        if (value["v"]?.numberValue?.long != 1L || value["alg"]?.stringValue != ALGORITHM) return null
        val chunk = value["chunk"]?.numberValue?.long?.takeIf(::isChunk) ?: return null
        val epoch = value["epoch"]?.numberValue?.long?.takeIf { it in 1..MAX_SAFE } ?: return null
        val keyring = value["keyring"]?.stringValue?.takeIf(KEYRING::matches) ?: return null
        val salt = value["salt"]?.stringValue?.let(::unbase64url)?.takeIf { it.size == KEY } ?: return null
        return Parsed(Header(keyring, epoch, chunk.toInt(), salt), raw, start)
    }

    private fun isChunk(size: Long) = size in 1024..(1 shl 20) && size and (size - 1) == 0L

    /** §2: the object's own key, from the keyring's key, the salt and the header's bytes. */
    private fun objectKey(key: ByteArray, header: ByteArray, salt: ByteArray): SecretKeySpec {
        val digest = MessageDigest.getInstance("SHA-256").digest(header)
        return SecretKeySpec(Hkdf.derive(key, salt, INFO + digest), "AES")
    }

    /** §3: the nonce is the chunk's number in 11 bytes, and a last one that says whether it is the last chunk. */
    private fun cipher(mode: Int, key: SecretKeySpec, index: Int, last: Boolean): Cipher {
        val nonce = ByteArray(12)
        for (at in 0 until 4) nonce[10 - at] = (index ushr (8 * at)).toByte()
        nonce[11] = if (last) 1 else 0
        return Cipher.getInstance("AES/GCM/NoPadding").apply { init(mode, key, GCMParameterSpec(TAG * 8, nonce)) }
    }

    private fun base64url(bytes: ByteArray) = Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)

    /** Null unless the text is exactly what [base64url] writes. */
    private fun unbase64url(text: String): ByteArray? = try {
        Base64.getUrlDecoder().decode(text).takeIf { base64url(it) == text }
    } catch (_: IllegalArgumentException) {
        null
    }
}
