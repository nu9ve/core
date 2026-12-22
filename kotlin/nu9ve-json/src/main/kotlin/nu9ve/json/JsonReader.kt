package nu9ve.json

import java.nio.ByteBuffer
import java.nio.charset.CharacterCodingException
import java.nio.charset.CodingErrorAction

/** Why a text is not a value of nu9ve-json-v1, and at which character. */
class JsonParseException(val problem: String, val offset: Int) : Exception("JSON: $problem at $offset")

/**
 * Strict RFC 8259 text in UTF-8: one value, nothing after it, no byte order mark. Rejects at reading what contract §5
 * rejects: `NaN`, `Infinity`, a decimal beyond a double (`1e400`) and a lone surrogate (`"\ud800"`). Integers of any
 * size stay exact, like Python's (but not beyond Python's 4300 digits), and decimals round to the nearest double,
 * ties to even. Nesting deeper than 128 levels is rejected too.
 */
@Throws(JsonParseException::class)
fun parseJson(bytes: ByteArray): JsonValue {
    val decoder = Charsets.UTF_8.newDecoder()
        .onMalformedInput(CodingErrorAction.REPORT)
        .onUnmappableCharacter(CodingErrorAction.REPORT)
    val text = try {
        decoder.decode(ByteBuffer.wrap(bytes)).toString()
    } catch (_: CharacterCodingException) {
        throw JsonParseException("invalid UTF-8", 0)
    }
    return JsonReader(text).read()
}

@Throws(JsonParseException::class)
fun parseJson(text: String): JsonValue {
    if (!isUnicode(text)) throw JsonParseException("lone surrogate", 0)
    return JsonReader(text).read()
}

/** The value, or null when the bytes are not one. */
fun parseJsonOrNull(bytes: ByteArray): JsonValue? = try {
    parseJson(bytes)
} catch (_: JsonParseException) {
    null
}

private class JsonReader(private val text: String) {
    private var index = 0

    fun read(): JsonValue {
        if (text.startsWith('\uFEFF')) fail("byte order mark")
        skipSpace()
        val value = value(0)
        skipSpace()
        if (index != text.length) fail("text after the value")
        return value
    }

    private fun fail(problem: String, at: Int = index): Nothing = throw JsonParseException(problem, at)

    /** The next character, or NUL at the end: no rule below accepts a raw NUL. */
    private fun peek(): Char = if (index < text.length) text[index] else END

    private fun skipSpace() {
        while (index < text.length && text[index] in " \t\n\r") index += 1
    }

    private fun literal(word: String, value: JsonValue): JsonValue {
        if (!text.startsWith(word, index)) fail("unexpected character")
        index += word.length
        return value
    }

    private fun value(depth: Int): JsonValue {
        if (depth > MAX_DEPTH) fail("nesting too deep")
        if (index >= text.length) fail("unexpected end")
        return when (text[index]) {
            '{' -> objectValue(depth)
            '[' -> arrayValue(depth)
            '"' -> JsonString(string())
            't' -> literal("true", JsonBoolean(true))
            'f' -> literal("false", JsonBoolean(false))
            'n' -> literal("null", JsonNull)
            '-', in '0'..'9' -> number()
            // NaN, Infinity and -Infinity land here or in number(): not JSON (contract §5).
            else -> fail("unexpected character")
        }
    }

    private fun objectValue(depth: Int): JsonValue {
        index += 1
        val members = LinkedHashMap<String, JsonValue>()
        skipSpace()
        if (peek() == '}') {
            index += 1
            return JsonObject.EMPTY
        }
        while (true) {
            skipSpace()
            if (peek() != '"') fail("expected a key")
            val key = string()
            skipSpace()
            if (peek() != ':') fail("expected ':'")
            index += 1
            skipSpace()
            // The last of two equal keys wins (contract §2).
            members[key] = value(depth + 1)
            skipSpace()
            if (peek() == ',') {
                index += 1
            } else if (peek() == '}') {
                index += 1
                return JsonObject.of(members)
            } else {
                fail("expected ',' or '}'")
            }
        }
    }

    private fun arrayValue(depth: Int): JsonValue {
        index += 1
        val items = ArrayList<JsonValue>()
        skipSpace()
        if (peek() == ']') {
            index += 1
            return JsonArray(items)
        }
        while (true) {
            skipSpace()
            items.add(value(depth + 1))
            skipSpace()
            if (peek() == ',') {
                index += 1
            } else if (peek() == ']') {
                index += 1
                return JsonArray(items)
            } else {
                fail("expected ',' or ']'")
            }
        }
    }

    private fun digits() {
        if (peek() !in '0'..'9') fail("invalid number")
        while (peek() in '0'..'9') index += 1
    }

    private fun number(): JsonNumber {
        val start = index
        if (peek() == '-') index += 1
        if (peek() == '0') index += 1 else digits()
        var integer = true
        if (peek() == '.') {
            integer = false
            index += 1
            digits()
        }
        if (peek() == 'e' || peek() == 'E') {
            integer = false
            index += 1
            if (peek() == '+' || peek() == '-') index += 1
            digits()
        }
        val written = text.substring(start, index)
        if (integer) {
            if (written.removePrefix("-").length > MAX_INTEGER_DIGITS) fail("integer too long", start)
            return JsonNumber.ofInteger(written) ?: fail("invalid number", start)
        }
        // Java's parser rounds to the nearest double, ties to even, as CPython's does.
        return JsonNumber.of(written.toDouble()) ?: fail("number beyond a double", start)
    }

    private fun hex4(): Int {
        if (index + 4 > text.length) fail("short \\u escape")
        var value = 0
        repeat(4) {
            val nibble = when (val c = text[index]) {
                in '0'..'9' -> c - '0'
                in 'a'..'f' -> c - 'a' + 10
                in 'A'..'F' -> c - 'A' + 10
                else -> fail("invalid \\u escape")
            }
            value = (value shl 4) or nibble
            index += 1
        }
        return value
    }

    private fun string(): String {
        index += 1
        val out = StringBuilder()
        var run = index
        while (true) {
            if (index >= text.length) fail("unterminated string")
            val c = text[index]
            if (c == '"') {
                out.append(text, run, index)
                index += 1
                return out.toString()
            }
            if (c.code < 0x20) fail("raw control character in string")
            if (c != '\\') {
                index += 1
                continue
            }
            out.append(text, run, index)
            escape(out)
            run = index
        }
    }

    private fun escape(out: StringBuilder) {
        val start = index
        index += 1
        if (index >= text.length) fail("unterminated escape")
        val kind = text[index]
        index += 1
        when (kind) {
            '"', '\\', '/' -> out.append(kind)
            'b' -> out.append('\b')
            'f' -> out.append('\u000C')
            'n' -> out.append('\n')
            'r' -> out.append('\r')
            't' -> out.append('\t')
            'u' -> {
                val first = hex4().toChar()
                // A surrogate without its pair is no character: it has no UTF-8 (contract §5).
                if (first.isLowSurrogate()) fail("lone surrogate", start)
                out.append(first)
                if (first.isHighSurrogate()) {
                    if (!text.startsWith("\\u", index)) fail("lone surrogate", start)
                    index += 2
                    val second = hex4().toChar()
                    if (!second.isLowSurrogate()) fail("lone surrogate", start)
                    out.append(second)
                }
            }
            else -> fail("invalid escape")
        }
    }

    private companion object {
        const val END = '\u0000'

        /** serde_json's default recursion limit, so hostile input cannot exhaust the stack. */
        const val MAX_DEPTH = 128

        /** CPython's default `sys.get_int_max_str_digits()`: `json.loads` refuses longer integers. */
        const val MAX_INTEGER_DIGITS = 4300
    }
}
