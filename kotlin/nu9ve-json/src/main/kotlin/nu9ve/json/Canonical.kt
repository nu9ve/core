package nu9ve.json

import java.math.BigDecimal
import java.math.MathContext
import java.math.RoundingMode
import kotlin.math.abs

// Canonical JSON (contracts/nu9ve-json-v1.md): the same bytes as CPython's
// `json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(',', ':'), allow_nan=False)`.
// Keys sorted by code point, no spaces, non-ASCII kept as UTF-8, Python's escapes and Python's float `repr`.
// data/json-vectors-v1.json checks it.

/** The canonical bytes as text. */
val JsonValue.canonicalText: String get() = StringBuilder().also { write(this, it) }.toString()

/** The canonical bytes (contract §1). */
val JsonValue.canonicalBytes: ByteArray get() = canonicalText.toByteArray(Charsets.UTF_8)

/** SHA-256 of the canonical bytes in lowercase hex (contract §6). */
val JsonValue.digest: String get() = sha256Hex(canonicalBytes)

private fun write(value: JsonValue, out: StringBuilder) {
    when (value) {
        is JsonNull -> out.append("null")
        is JsonBoolean -> out.append(value.value)
        is JsonNumber -> out.append(value.text)
        is JsonString -> writeString(value.value, out)
        is JsonArray -> {
            out.append('[')
            value.items.forEachIndexed { i, item ->
                if (i > 0) out.append(',')
                write(item, out)
            }
            out.append(']')
        }
        is JsonObject -> {
            out.append('{')
            value.members.entries.sortedWith { a, b -> compareCodePoints(a.key, b.key) }.forEachIndexed { i, member ->
                if (i > 0) out.append(',')
                writeString(member.key, out)
                out.append(':')
                write(member.value, out)
            }
            out.append('}')
        }
    }
}

/** Python json's escapes with ensure_ascii=False (contract §4). Every other character goes as it is. */
private fun writeString(text: String, out: StringBuilder) {
    out.append('"')
    for (c in text) {
        when {
            c == '"' -> out.append("\\\"")
            c == '\\' -> out.append("\\\\")
            c == '\n' -> out.append("\\n")
            c == '\r' -> out.append("\\r")
            c == '\t' -> out.append("\\t")
            c == '\b' -> out.append("\\b")
            c == '\u000C' -> out.append("\\f")
            c.code < 0x20 -> out.append("\\u00").append(HEX[c.code shr 4]).append(HEX[c.code and 0xF])
            else -> out.append(c)
        }
    }
    out.append('"')
}

/**
 * Order by Unicode code point, which is the order of the UTF-8 bytes (contract §2) and not that of `String`:
 * a surrogate, which stands for a code point above U+FFFF, goes after the whole basic plane.
 */
fun compareCodePoints(a: String, b: String): Int {
    fun rank(c: Char) = if (c.isSurrogate()) c.code + 0x10000 else c.code
    for (i in 0 until minOf(a.length, b.length)) {
        if (a[i] != b[i]) return rank(a[i]) - rank(b[i])
    }
    return a.length - b.length
}

/**
 * CPython's `float.__repr__` (contract §3.2): the shortest digits that read back as the same double, in fixed
 * notation unless the decimal point position is ≤ -4 or > 16, then with a signed exponent of at least two digits
 * (`1e-07`, `1.5e+300`), and `.0` on integral values in fixed notation. `NaN`, `Infinity` and `-Infinity` for the
 * non-finite, which have no canonical form.
 */
fun pythonFloatRepr(value: Double): String {
    if (value.isNaN()) return "NaN"
    if (value.isInfinite()) return if (value > 0) "Infinity" else "-Infinity"
    val sign = if (value.toRawBits() < 0) "-" else ""
    if (value == 0.0) return "${sign}0.0"
    val shortest = shortestDecimal(abs(value)).stripTrailingZeros()
    val digits = shortest.unscaledValue().toString()
    val point = digits.length - shortest.scale()
    if (point <= -4 || point > 16) {
        val mantissa = if (digits.length == 1) digits else "${digits[0]}.${digits.substring(1)}"
        val exponent = point - 1
        val magnitude = abs(exponent).toString().padStart(2, '0')
        return "$sign${mantissa}e${if (exponent < 0) "-" else "+"}$magnitude"
    }
    return sign + when {
        point <= 0 -> "0." + "0".repeat(-point) + digits
        point >= digits.length -> digits + "0".repeat(point - digits.length) + ".0"
        else -> digits.substring(0, point) + "." + digits.substring(point)
    }
}

/**
 * The decimal with the fewest digits that reads back as [value] (positive), the closest one if there are several.
 * `Double.toString` is not enough: before Java 19, and on Android, it sometimes writes one digit too many. It does
 * give a good place to start from.
 */
private fun shortestDecimal(value: Double): BigDecimal {
    val exact = BigDecimal(value)
    var digits = BigDecimal(value.toString()).stripTrailingZeros().precision().coerceAtMost(17)
    var best = readsBack(exact, value, digits)
    while (best == null) {
        digits += 1
        best = readsBack(exact, value, digits)
    }
    var found: BigDecimal = best
    while (digits > 1) {
        digits -= 1
        found = readsBack(exact, value, digits) ?: break
    }
    return found
}

/** [exact] with that many digits, if some rounding reads back as [value]: the nearest first, then either side. */
private fun readsBack(exact: BigDecimal, value: Double, digits: Int): BigDecimal? {
    for (mode in arrayOf(RoundingMode.HALF_EVEN, RoundingMode.DOWN, RoundingMode.UP)) {
        val rounded = exact.round(MathContext(digits, mode))
        if (rounded.toString().toDouble() == value) return rounded
    }
    return null
}
