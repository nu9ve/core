package nu9ve.items

import nu9ve.json.JsonObject
import nu9ve.json.JsonValue

// The field checks of nu9ve-items-v1 §2, one by one.

private const val MAX_SAFE = (1L shl 53) - 1
private val KINDS = setOf("note", "link", "sound", "idea", "annotation")
private val RELS = setOf("derived_from", "during", "about", "same_as", "annotates")
private val SET_KEYS = listOf("title", "done", "pinned", "project", "tags_add", "tags_remove")

internal fun isDigit(c: Char): Boolean = c in '0'..'9'

internal fun isLower(c: Char): Boolean = c in 'a'..'z'

private fun isAlpha(c: Char): Boolean = c in 'a'..'z' || c in 'A'..'Z'

private fun isLowerHex(c: Char): Boolean = isDigit(c) || c in 'a'..'f'

internal fun utf8Size(text: String): Int = text.toByteArray(Charsets.UTF_8).size

internal fun isControl(c: Char, allowLines: Boolean = false): Boolean =
    if (allowLines && (c == '\n' || c == '\r' || c == '\t')) false else c.code < 0x20 || c.code in 0x7F..0x9F

/** Starts with a lowercase letter; then lowercase letters, digits and [extra]. */
internal fun isLowerName(name: String, max: Int, extra: String): Boolean =
    name.length in 1..max && isLower(name[0]) && name.all { isLower(it) || isDigit(it) || it in extra }

internal fun isDriveAbsolute(value: String): Boolean =
    value.length >= 3 && isAlpha(value[0]) && value[1] == ':' && value[2] == '\\'

/** `\\server\share\…`, a network folder of Windows. Not a device path (`\\?\`, `\\.\`). */
private fun isUnc(value: String): Boolean {
    if (!value.startsWith("\\\\")) return false
    val parts = value.substring(2).split('\\')
    return parts.size >= 3 && parts.take(2).all { it.isNotEmpty() && it != "?" && '/' !in it }
}

/** 1 to [max] code points, no control characters. */
internal fun isShortText(value: JsonValue?, max: Int): Boolean {
    val text = value?.stringValue ?: return false
    return text.codePointCount(0, text.length) in 1..max && text.none { isControl(it) }
}

internal fun isUuid4(value: String): Boolean {
    if (value.length != 36) return false
    val dashes = setOf(8, 13, 18, 23)
    val shaped = value.indices.all { if (it in dashes) value[it] == '-' else isLowerHex(value[it]) }
    return shaped && value[14] == '4' && value[19] in "89ab"
}

internal fun safeInteger(value: JsonValue?, min: Long): Long? =
    value?.numberValue?.long?.takeIf { it in min..MAX_SAFE }

internal fun isLanguage(value: String): Boolean {
    val parts = value.split('-')
    return parts[0].length in 2..3 && parts[0].all(::isLower) &&
        parts.drop(1).all { part -> part.length in 2..8 && part.all { isAlpha(it) || isDigit(it) } }
}

internal fun isProfileId(value: String): Boolean =
    value.length in 1..32 && value[0] != '-' && value.all { isLower(it) || isDigit(it) || it == '-' }

/** §2: absent and null are the same; anything else has to pass [check]. */
internal fun optional(doc: JsonObject, key: String, check: (JsonValue) -> Boolean): Boolean {
    val value = doc[key]
    return value == null || value.isNull || check(value)
}

/** The list under [key]: empty when absent or null, null when it is not a list. */
internal fun optionalList(doc: JsonObject, key: String): List<JsonValue>? {
    val value = doc[key]
    return if (value == null || value.isNull) emptyList() else value.arrayValue
}

internal fun isTagList(tags: List<JsonValue>): Boolean =
    tags.size <= 64 && tags.all { isShortText(it, 64) } && tags.toSet().size == tags.size

private fun isAbsolutePath(value: String): Boolean =
    value.isNotEmpty() && utf8Size(value) <= 4096 && value.none { isControl(it) } &&
        (value.startsWith("/") || isDriveAbsolute(value) || isUnc(value)) &&
        value.split('/', '\\').none { it == "." || it == ".." }

/** §2.3: `sha256` and `bytes` have to be there, though they may be null. */
internal fun isFile(value: JsonValue): Boolean {
    val file = value.objectValue ?: return false
    if (file["sha256"] == null || file["bytes"] == null) return false
    return file["role"]?.stringValue?.let { isLowerName(it, 32, "_") } == true &&
        file["path"]?.stringValue?.let(::isAbsolutePath) == true &&
        optional(file, "sha256") { sha -> sha.stringValue?.let { it.length == 64 && it.all(::isLowerHex) } == true } &&
        optional(file, "bytes") { safeInteger(it, 0) != null }
}

private fun isAppKind(kind: String): Boolean {
    val dot = kind.indexOf('.')
    return kind.startsWith("x-") && dot >= 2 &&
        Items.isApp(kind.substring(2, dot)) && isLowerName(kind.substring(dot + 1), 32, "_")
}

internal fun isKind(kind: String): Boolean = kind in KINDS || isAppKind(kind)

private fun isTargetId(id: String): Boolean =
    id.length in 1..128 && id.all { isAlpha(it) || isDigit(it) || it in "._:-" }

/** §2.4. */
internal fun isRef(value: JsonValue): Boolean {
    val ref = value.objectValue ?: return false
    val rel = ref["rel"]?.stringValue
    val target = ref["target"]?.objectValue ?: return false
    return rel in RELS &&
        target["app"]?.stringValue?.let(Items::isApp) == true &&
        target["kind"]?.stringValue?.let { isLowerName(it, 32, "_-") || isAppKind(it) } == true &&
        target["id"]?.stringValue?.let(::isTargetId) == true &&
        optional(ref, "t_us") { rel == "during" && safeInteger(it, 0) != null }
}

internal fun isCommandId(id: String): Boolean {
    val parts = id.split('.')
    return id.length <= 64 && parts.size >= 2 && parts.all { isLowerName(it, 64, "_") }
}

/** §2.2. In `body` a field that is there has to be right: only `revision`, `title` and `project` may be null. */
internal fun isBody(kind: String, body: JsonObject, files: List<JsonValue>, refs: List<JsonValue>): Boolean =
    when (kind) {
        "note" -> isNote(body)
        "link" -> body["url"]?.stringValue?.let(Items::isUrl) == true && present(body, "favorite", ::isBoolean)
        "sound" -> isSound(body, files)
        "annotation" -> isAnnotation(body) && refs.count { it["rel"]?.stringValue == "annotates" } == 1
        else -> true
    }

private fun present(doc: JsonObject, key: String, check: (JsonValue) -> Boolean): Boolean =
    doc[key]?.let(check) ?: true

private fun isBoolean(value: JsonValue): Boolean = value.booleanValue != null

private fun isNumber(value: JsonValue): Boolean = value.numberValue != null

private fun isNote(body: JsonObject): Boolean {
    val input = body["input"]?.stringValue
    if (input != "voice" && input != "typed") return false
    if (!present(body, "duration_s") { value -> value.numberValue?.let { it.double >= 0 } == true }) return false
    return present(body, "transcript") { value ->
        val transcript = value.objectValue
        transcript != null && isShortText(transcript["model"], 128) && transcript["final"]?.booleanValue != null &&
            optional(transcript, "revision") { isShortText(it, 128) }
    }
}

private fun isSound(body: JsonObject, files: List<JsonValue>): Boolean {
    val duration = body["duration_s"]?.numberValue?.double ?: return false
    val channels = body["channels"]?.numberValue?.long ?: return false
    return duration > 0 && channels in 1..32 && safeInteger(body["sample_rate"], 1) != null &&
        present(body, "gain", ::isNumber) &&
        present(body, "mode") { it.stringValue in setOf("once", "loop", "hold") } &&
        files.any { it["role"]?.stringValue == "audio" && it["sha256"]?.isNull == false }
}

private fun isAnnotation(body: JsonObject): Boolean {
    val set = body["set"]?.objectValue ?: return false
    return SET_KEYS.any { set[it] != null } &&
        optional(set, "title") { isShortText(it, 512) } &&
        optional(set, "project") { isShortText(it, 128) } &&
        listOf("done", "pinned").all { present(set, it, ::isBoolean) } &&
        listOf("tags_add", "tags_remove").all { key ->
            present(set, key) { value -> value.arrayValue?.let(::isTagList) == true }
        }
}
