package nu9ve.transcript

import nu9ve.json.JsonArray
import nu9ve.json.JsonNumber
import nu9ve.json.JsonObject
import nu9ve.json.JsonValue
import nu9ve.json.parseJsonOrNull

/**
 * nu9ve-transcript-v1: one document (§2), its normal form (§3) and the lines of live captions (§4), case by case like
 * the reference, `scripts/transcript-examples.py`.
 */
object Transcript {
    const val CONTRACT = "nu9ve-transcript/1"

    /** §1: a document is read up to this size. */
    const val MAX_DOCUMENT = 64 * 1024 * 1024

    /** §4: one line of `captions.ndjson`, without its newline. */
    const val MAX_CAPTION_LINE = 16 * 1024

    private const val MAX_SAFE = (1L shl 53) - 1
    private val REQUIRED = listOf("contract", "duration", "text", "words", "segments")
    private val LANGUAGE = Regex("[a-z]{2,3}(-[A-Za-z0-9]{2,8})*")
    private val PROVIDER = Regex("[a-z][a-z0-9_]{0,63}")

    // §2 one document

    private fun isShortText(value: JsonValue, max: Int): Boolean {
        val text = value.stringValue ?: return false
        return text.codePointCount(0, text.length) in 1..max && text.none { isControl(it) }
    }

    /** Absent and null are the same; anything else has to pass [check]. */
    private fun optional(doc: JsonObject, key: String, check: (JsonValue) -> Boolean): Boolean {
        val value = doc[key]
        return value == null || value.isNull || check(value)
    }

    private fun isRow(value: JsonValue, textKey: String): Boolean {
        val row = value.objectValue ?: return false
        return finite(row["start"]) != null && finite(row["end"]) != null && row[textKey]?.stringValue != null &&
            optional(row, "confidence") { confidence -> finite(confidence)?.let { it in 0.0..1.0 } == true } &&
            optional(row, "speaker_id") { isShortText(it, 64) }
    }

    private fun areRows(value: JsonValue?, textKey: String): Boolean =
        value?.arrayValue?.all { isRow(it, textKey) } == true

    private fun areEvents(value: JsonValue): Boolean = areRows(value, "text") && value.arrayValue.orEmpty().all { row ->
        val kind = row["kind"]?.stringValue
        kind != null && kind.codePointCount(0, kind.length) <= 64 && kind.none { isControl(it) }
    }

    /** §2.4 without the normal form: the first reason the value is not a transcript, or null. */
    fun shapeProblem(value: JsonValue): String? {
        val doc = value.objectValue ?: return "not_object"
        REQUIRED.firstOrNull { doc[it] == null }?.let { return "missing_$it" }
        val duration = finite(doc["duration"])
        return when {
            doc["contract"]?.stringValue != CONTRACT -> "unknown_contract"
            duration == null || duration < 0 -> "bad_duration"
            !optional(doc, "language") { it.stringValue?.let(LANGUAGE::matches) == true } -> "bad_language"
            !optional(doc, "provider") { it.stringValue?.let(PROVIDER::matches) == true } -> "bad_provider"
            !optional(doc, "model") { isShortText(it, 256) } -> "bad_model"
            !optional(doc, "revision") { isShortText(it, 128) } -> "bad_revision"
            !optional(doc, "epoch_us") { epoch -> epoch.numberValue?.long?.let { it in 0..MAX_SAFE } == true } -> "bad_epoch"
            doc["text"]?.stringValue == null -> "bad_text"
            !areRows(doc["words"], "word") -> "bad_words"
            !areRows(doc["segments"], "text") -> "bad_segments"
            !optional(doc, "events", ::areEvents) -> "bad_events"
            else -> null
        }
    }

    /** §2.4 on a parsed value: null when it is a transcript in normal form. */
    fun problem(value: JsonValue): String? {
        shapeProblem(value)?.let { return it }
        val normal = normalize(value)
        val same = listOf("text", "words", "segments", "events").all { key ->
            sameValue(normal[key]!!, value[key] ?: JsonArray(emptyList()))
        }
        return if (same) null else "not_canonical"
    }

    /** §2.4 on a document's bytes. */
    fun problem(bytes: ByteArray): String? {
        if (bytes.size > MAX_DOCUMENT) return "too_large"
        if (bytes.size >= 3 && bytes[0] == 0xEF.toByte() && bytes[1] == 0xBB.toByte() && bytes[2] == 0xBF.toByte()) {
            return "bom"
        }
        val value = parseJsonOrNull(bytes) ?: return "not_json"
        return problem(value)
    }

    /** §3: equal JSON with numbers compared by their value, so `1` equals `1.0`. */
    fun sameValue(a: JsonValue, b: JsonValue): Boolean = when {
        a is JsonNumber && b is JsonNumber -> {
            val x: Double = a.double
            val y: Double = b.double
            x == y
        }
        a is JsonArray && b is JsonArray ->
            a.items.size == b.items.size && a.items.indices.all { sameValue(a.items[it], b.items[it]) }
        a is JsonObject && b is JsonObject ->
            a.size == b.size && a.members.all { (key, value) -> b[key]?.let { sameValue(value, it) } == true }
        else -> a == b
    }

    /** §3: the normal form of a document that passes [shapeProblem]. */
    fun normalize(value: JsonValue): JsonObject = normalForm(value.objectValue!!)

    /** §3 step 1: every control character becomes a space, then White_Space is trimmed from both ends. */
    fun clean(text: String, allowLines: Boolean = false): String {
        val spaced = StringBuilder(text.length)
        for (c in text) spaced.append(if (isControl(c, allowLines)) ' ' else c)
        return spaced.toString().trim(::isWhiteSpace)
    }

    // §4 live captions

    /** §4: the first reason a line of `captions.ndjson` is not one, or null. */
    fun captionProblem(line: ByteArray): String? {
        if (line.size > MAX_CAPTION_LINE) return "too_large"
        val value = parseJsonOrNull(line) ?: return "not_json"
        val doc = value.objectValue ?: return "not_object"
        listOf("t", "u", "kind", "text").firstOrNull { doc[it] == null }?.let { return "missing_$it" }
        val time = finite(doc["t"])
        val utterance = doc["u"]?.numberValue?.long
        val text = doc["text"]?.stringValue
        return when {
            time == null || time < 0 -> "bad_t"
            utterance == null || utterance !in 0..MAX_SAFE -> "bad_u"
            doc["kind"]?.stringValue !in setOf("partial", "final") -> "bad_kind"
            text == null || text.any { isControl(it) } -> "bad_text"
            else -> null
        }
    }
}

/** §4: what a viewer shows: the finals in utterance order and the open partial, if any. Not for several threads. */
class CaptionsView {
    private val finals = java.util.TreeMap<Long, String>()
    private var open: Pair<Long, String>? = null

    /** The finals so far, in utterance order. */
    val finalTexts: List<String> get() = finals.values.toList()

    val partial: String? get() = open?.second

    /** Reads one line; an invalid one is skipped. */
    fun read(line: ByteArray) {
        if (Transcript.captionProblem(line) != null) return
        val doc = parseJsonOrNull(line) ?: return
        val utterance = doc["u"]?.numberValue?.long ?: return
        val text = doc["text"]?.stringValue ?: return
        if (utterance in finals.keys) return
        val current = open
        if (doc["kind"]?.stringValue == "final") {
            finals[utterance] = text
            if (current?.first == utterance) open = null
        } else if (current == null || utterance >= current.first) {
            open = utterance to text
        }
    }
}

internal fun isControl(c: Char, allowLines: Boolean = false): Boolean =
    if (allowLines && (c == '\n' || c == '\r' || c == '\t')) false else c.code < 0x20 || c.code in 0x7F..0x9F

/** A finite JSON number as a double; booleans are not numbers. */
internal fun finite(value: JsonValue?): Double? =
    value?.numberValue?.double?.takeUnless { it.isNaN() || it.isInfinite() }

/** Unicode's White_Space property, the only characters §3 trims. */
internal fun isWhiteSpace(c: Char): Boolean = when (c.code) {
    in 0x09..0x0D, 0x20, 0x85, 0xA0, 0x1680, in 0x2000..0x200A, 0x2028, 0x2029, 0x202F, 0x205F, 0x3000 -> true
    else -> false
}
