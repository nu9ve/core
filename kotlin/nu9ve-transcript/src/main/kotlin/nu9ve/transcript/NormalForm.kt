package nu9ve.transcript

import nu9ve.json.JsonArray
import nu9ve.json.JsonObject
import nu9ve.json.JsonString
import nu9ve.json.JsonValue
import nu9ve.json.json
import nu9ve.json.jsonObject

// The normal form of nu9ve-transcript-v1 §3, in the order of its steps. The rows are known to have the right shape.

/** §3 step 5: a longer gap, or a longer segment, starts a new segment. */
private const val GAP = 0.9
private const val SPAN = 8.0

/** §3 step 2: the shortest a row lasts. */
private const val MINIMUM = 0.001

private val JsonObject.start: Double get() = this["start"]!!.numberValue!!.double
private val JsonObject.end: Double get() = this["end"]!!.numberValue!!.double

private fun JsonObject.text(key: String): String = this[key]!!.stringValue!!

internal fun normalForm(doc: JsonObject): JsonObject {
    val duration = doc["duration"]!!.numberValue!!.double
    val words = normalRows(doc["words"], "word", duration)
    val segments = normalRows(doc["segments"], "text", duration).ifEmpty { segmentsOf(words) }
    val events = clamped(doc["events"], duration, event = true).filter { Transcript.clean(it.text("text")).isNotEmpty() }
    val text = Transcript.clean(doc.text("text"), allowLines = true)
        .ifEmpty { Transcript.clean(segments.joinToString(" ") { it.text("text") }) }
    return doc.with(
        jsonObject(
            "text" to text,
            "words" to JsonArray(words),
            "segments" to JsonArray(segments),
            "events" to JsonArray(events),
        ).members,
    )
}

/** Steps 1 to 4 for words and segments. */
private fun normalRows(rows: JsonValue?, textKey: String, duration: Double): List<JsonObject> =
    clamped(rows, duration, event = false)
        .map { it.with(textKey, JsonString(Transcript.clean(it.text(textKey)))) }
        .filter { it.text(textKey).isNotEmpty() && it.end > it.start }

/** Steps 2 and 3: each row inside the audio, then a stable sort by start and end. */
private fun clamped(rows: JsonValue?, duration: Double, event: Boolean): List<JsonObject> =
    rows?.arrayValue.orEmpty().map { value ->
        val row = value.objectValue!!
        val (start, end) = clamp(row.start, row.end, duration, event)
        row.with(mapOf("start" to json(start), "end" to json(end)))
    }.sortedWith(compareBy<JsonObject>({ it.start }, { it.end }))

/** Python's `max` and `min` of two floats: the first unless the second is strictly beyond it. */
private fun larger(a: Double, b: Double): Double = if (b > a) b else a

private fun smaller(a: Double, b: Double): Double = if (b < a) b else a

private fun clamp(from: Double, to: Double, duration: Double, event: Boolean): Pair<Double, Double> {
    var start = larger(0.0, from)
    var end = larger(start + MINIMUM, to)
    if (duration > 0) {
        start = smaller(start, if (event) larger(0.0, duration - MINIMUM) else duration)
        end = smaller(larger(start + MINIMUM, end), duration)
    }
    return start to end
}

/** Step 5: words grouped while the gap is at most 0.9 s and the segment at most 8 s. */
private fun segmentsOf(words: List<JsonObject>): List<JsonObject> {
    val groups = ArrayList<MutableList<JsonObject>>()
    for (word in words) {
        val group = groups.lastOrNull()
        if (group == null || word.start - group.last().end > GAP || word.end - group.first().start > SPAN) {
            groups.add(mutableListOf(word))
        } else {
            group.add(word)
        }
    }
    return groups.map { group ->
        jsonObject(
            "start" to group.first()["start"],
            "end" to group.last()["end"],
            "text" to Transcript.clean(group.joinToString(" ") { it.text("word") }),
        )
    }
}
