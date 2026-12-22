package nu9ve.json

/**
 * A JSON value as nu9ve-json-v1 sees it: what its canonical bytes need and nothing else.
 *
 * Numbers keep their canonical text (an integer stays an integer, `1.0` is not `1`), strings are compared exactly
 * and an object's keys are sorted only when written. Two values are equal when their canonical bytes are. A value
 * cannot hold NaN, an infinity or a lone surrogate, so writing it never fails.
 */
sealed interface JsonValue {
    operator fun get(key: String): JsonValue? = (this as? JsonObject)?.members?.get(key)

    operator fun get(index: Int): JsonValue? = (this as? JsonArray)?.items?.getOrNull(index)

    val stringValue: String? get() = (this as? JsonString)?.value
    val booleanValue: Boolean? get() = (this as? JsonBoolean)?.value
    val numberValue: JsonNumber? get() = this as? JsonNumber
    val arrayValue: List<JsonValue>? get() = (this as? JsonArray)?.items
    val objectValue: JsonObject? get() = this as? JsonObject
    val isNull: Boolean get() = this === JsonNull
}

data object JsonNull : JsonValue

data class JsonBoolean(val value: Boolean) : JsonValue

data class JsonString(val value: String) : JsonValue {
    init {
        require(isUnicode(value)) { "A lone surrogate has no UTF-8" }
    }
}

data class JsonArray(val items: List<JsonValue>) : JsonValue

/**
 * A JSON number by its canonical text (contract §3): an integer in decimal (`-0` is `0`, as in Python), or a finite
 * double as CPython's `repr` writes it. Two numbers are equal when their text is, so `-0.0` is not `0.0`.
 */
class JsonNumber private constructor(
    /** The canonical text, exactly as it goes into the canonical bytes. */
    val text: String,
    /** Written without fraction or exponent. Doubles never are: `1.0` stays a double. */
    val isInteger: Boolean,
) : JsonValue {
    /** The integer, or null for a decimal or one beyond 64 bits. */
    val long: Long? get() = if (isInteger) text.toLongOrNull() else null

    /** The double: exact for a decimal, the nearest one for an integer (infinite beyond the range). */
    val double: Double get() = text.toDouble()

    override fun equals(other: Any?): Boolean = other is JsonNumber && other.text == text

    override fun hashCode(): Int = text.hashCode()

    override fun toString(): String = text

    companion object {
        private val INTEGER = Regex("-?(0|[1-9][0-9]*)")

        fun of(value: Long): JsonNumber = JsonNumber(value.toString(), true)

        /** Null for NaN and the infinities, which have no canonical form (contract §3.3). */
        fun of(value: Double): JsonNumber? =
            if (value.isNaN() || value.isInfinite()) null else JsonNumber(pythonFloatRepr(value), false)

        /** An integer of any size as JSON writes it, like Python's `int`. Null for anything else. */
        fun ofInteger(text: String): JsonNumber? =
            if (INTEGER.matches(text)) JsonNumber(if (text == "-0") "0" else text, true) else null
    }
}

/**
 * An immutable JSON object. Setting a key again keeps its first place and the last value, like a Python dict, so
 * `{"a":1,"a":2}` reads as `{"a":2}`. Equality ignores the order.
 */
class JsonObject private constructor(val members: Map<String, JsonValue>) : JsonValue {
    val keys: Set<String> get() = members.keys
    val size: Int get() = members.size
    val isEmpty: Boolean get() = members.isEmpty()

    /** A copy with these members set on top. */
    fun with(changes: Map<String, JsonValue>): JsonObject = of(LinkedHashMap(members).apply { putAll(changes) })

    fun with(key: String, value: JsonValue): JsonObject = with(mapOf(key to value))

    /** A copy without that key. */
    fun without(key: String): JsonObject = JsonObject(LinkedHashMap(members).apply { remove(key) })

    override fun equals(other: Any?): Boolean = other is JsonObject && other.members == members

    override fun hashCode(): Int = members.hashCode()

    override fun toString(): String = canonicalText

    companion object {
        val EMPTY = JsonObject(emptyMap())

        /** Copies the members, so a later change to that map does not reach the object. */
        fun of(members: Map<String, JsonValue>): JsonObject {
            require(members.keys.all(::isUnicode)) { "A lone surrogate has no UTF-8" }
            return JsonObject(LinkedHashMap(members))
        }
    }
}

/** An object from Kotlin values, as [json] reads each one. */
fun jsonObject(vararg members: Pair<String, Any?>): JsonObject =
    JsonObject.of(members.associate { (key, value) -> key to json(value) })

/** An array from Kotlin values, as [json] reads each one. */
fun jsonArray(vararg items: Any?): JsonArray = JsonArray(items.map(::json))

/**
 * A value from null, a `Boolean`, a `String`, an `Int` or `Long`, a finite `Double` (always written as a decimal:
 * `41.0`), a `List`, a `Map` with text keys, or a [JsonValue] as it is. Anything else is a programming error.
 */
fun json(value: Any?): JsonValue = when (value) {
    null -> JsonNull
    is JsonValue -> value
    is Boolean -> JsonBoolean(value)
    is String -> JsonString(value)
    is Int -> JsonNumber.of(value.toLong())
    is Long -> JsonNumber.of(value)
    is Double -> requireNotNull(JsonNumber.of(value)) { "A number that is not finite has no JSON" }
    is List<*> -> JsonArray(value.map(::json))
    is Map<*, *> -> JsonObject.of(value.entries.associate { (key, item) -> key as String to json(item) })
    else -> throw IllegalArgumentException("${value::class.java.name} is not a JSON value")
}

/** Whether every surrogate of the text has its pair, so the text has a UTF-8 form (contract §5). */
fun isUnicode(text: String): Boolean {
    var i = 0
    while (i < text.length) {
        val c = text[i]
        if (c.isLowSurrogate()) return false
        if (c.isHighSurrogate()) {
            if (i + 1 >= text.length || !text[i + 1].isLowSurrogate()) return false
            i += 1
        }
        i += 1
    }
    return true
}
