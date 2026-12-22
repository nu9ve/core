package nu9ve.words

import java.security.MessageDigest
import java.text.Normalizer
import java.util.Locale

/** nu9ve-words-v1 §2: the first problem reading what a person typed. */
sealed class WordsException(val code: String) : Exception(code) {
    class WrongCount : WordsException("wrong_count")

    /** A word that is not in the list; [position] counts from 1. The word itself is not kept: it is part of a key. */
    class UnknownWord(val position: Int) : WordsException("unknown_word")

    class BadChecksum : WordsException("bad_checksum")
}

/**
 * nu9ve-words-v1: bytes as Spanish words a person reads, compares or types: a key in 12 to 24 words (§2) and the
 * fingerprint of a public key in six (§3). The reference is `scripts/words-examples.py`.
 */
object Words {
    /** The 2048 words of the Spanish BIP-39 list, in order, in NFC. */
    val list: List<String> by lazy { LIST.split(' ', '\n').filter { it.isNotEmpty() } }

    private val stripped by lazy { list.map(::plain) }
    private val index by lazy { stripped.withIndex().associate { (at, word) -> word to at } }

    private const val BITS = 11
    private val counts = setOf(12, 15, 18, 21, 24)
    private val marks = Regex("\\p{Mn}+")
    private val separators = Regex("[\\s,]+")

    /** §2: lowercase, without accents or diaeresis, also when they come as combining marks; `ñ` becomes `n`. */
    fun plain(text: String): String =
        Normalizer.normalize(text.lowercase(Locale.ROOT), Normalizer.Form.NFD).replace(marks, "")

    /** §2: a key of 16, 20, 24, 28 or 32 bytes as its words, with accents. Null for another length. */
    fun words(key: ByteArray): List<String>? {
        if (key.size !in 16..32 || key.size % 4 != 0) return null
        // The checksum is at most 8 bits, so one byte of the digest is enough.
        val bits = key + sha256(key)[0]
        return List((key.size * 8 + key.size / 4) / BITS) { list[number(bits, it * BITS, BITS)] }
    }

    /**
     * §2: the bytes of what a person typed, separated by spaces, tabs, newlines or commas; with or without accents
     * and capitals; each word whole or by its first four letters or more.
     */
    fun key(text: String): ByteArray {
        val tokens = text.split(separators).filter { it.isNotEmpty() }
        if (tokens.size !in counts) throw WordsException.WrongCount()
        val total = tokens.size * BITS
        val checkBits = total / 33
        // Every word's bits one after the other, and the checksum at the end.
        val bits = ByteArray((total + 7) / 8)
        tokens.forEachIndexed { position, token ->
            val word = find(token) ?: throw WordsException.UnknownWord(position + 1)
            for (bit in 0 until BITS) {
                if (word shr (BITS - 1 - bit) and 1 == 0) continue
                val at = position * BITS + bit
                bits[at / 8] = (bits[at / 8].toInt() or (0x80 shr at % 8)).toByte()
            }
        }
        val key = bits.copyOf((total - checkBits) / 8)
        val check = number(bits, total - checkBits, checkBits)
        if (check != number(sha256(key), 0, checkBits)) throw WordsException.BadChecksum()
        return key
    }

    /**
     * §3: the six words of a public key's fingerprint: the first 66 bits of the SHA-256 of the bytes that identify it.
     * Show them with their accents, numbered, and say that they are not a key.
     */
    fun fingerprint(bytes: ByteArray): List<String> {
        val digest = sha256(bytes)
        return List(6) { list[number(digest, it * BITS, BITS)] }
    }

    private fun find(token: String): Int? {
        val wanted = plain(token)
        index[wanted]?.let { return it }
        if (wanted.length < 4) return null
        return stripped.indices.filter { stripped[it].startsWith(wanted) }.singleOrNull()
    }

    /** The [count] bits from [start], as a number. */
    private fun number(bytes: ByteArray, start: Int, count: Int): Int =
        (start until start + count).fold(0) { value, at ->
            (value shl 1) or ((bytes[at / 8].toInt() shr (7 - at % 8)) and 1)
        }

    private fun sha256(bytes: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(bytes)
}
