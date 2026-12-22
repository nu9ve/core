package nu9ve.items

import java.io.File
import nu9ve.json.JsonObject
import nu9ve.json.JsonValue
import nu9ve.json.parseJsonOrNull

/**
 * The suite's captured elements (nu9ve-items-v1): the pure rules of §1 to §3, case by case like the reference,
 * `scripts/items-examples.py`. `readFolder`, `readApp`, `readRoot`, `join` and `resolve` read them; [ItemsWriter]
 * writes them.
 */
object Items {
    const val CONTRACT = "nu9ve-items/1"

    /** §2: one line, without its newline. */
    const val MAX_LINE = 128 * 1024

    /** §2: the text of an element, in UTF-8 bytes. */
    const val MAX_TEXT = 64 * 1024

    /** §4: the index is read up to this size. */
    const val MAX_INDEX = 64 * 1024 * 1024

    /** §1.1: the folder of the replicas under the root. */
    const val REMOTE = "_remote"

    /** §3.2: the contract of `replica.json`. */
    const val REPLICA_CONTRACT = "nu9ve-items-replica/1"

    private val REQUIRED = listOf(
        "contract", "id", "app", "kind", "rev", "seq", "created_at", "updated_at", "deleted", "privacy", "body",
    )
    private val PRIVACY = setOf("public", "restricted", "personal")
    private val TRIGGERS = setOf("ui", "hotkey", "midi", "menu", "mcp", "voice", "automation", "import")

    // §1 folder and names

    /**
     * §1 on a computer: `NU9VE_ITEMS_DIR` (absolute) or the folder under the user's (or the QA root's) application
     * data. Null means there is no folder: a relative override disables it.
     */
    fun directory(windows: Boolean, environment: Map<String, String>, qaRoot: String?): String? {
        environment["NU9VE_ITEMS_DIR"]?.let { override ->
            val absolute = if (windows) isDriveAbsolute(override) else override.startsWith("/")
            return if (absolute) override else null
        }
        if (windows) {
            val base = qaRoot?.let { "$it\\AppData\\Local" } ?: environment["LOCALAPPDATA"] ?: return null
            return "$base\\nu9ve\\items"
        }
        val home = qaRoot ?: environment["HOME"] ?: return null
        return "$home/Library/Application Support/nu9ve/items"
    }

    /** §1 on Android: under the app's private folder (`Context.filesDir`), or under its QA root. */
    fun androidDirectory(filesDir: File): File = File(filesDir, "nu9ve/items")

    /** §1: an app folder name, `^[a-z][a-z0-9-]{0,31}$`. */
    fun isApp(name: String): Boolean = isLowerName(name, 32, "-")

    /** §1: `AAAA-MM`. */
    fun isMonth(name: String): Boolean {
        if (name.length != 7 || name[4] != '-' || !name.substring(0, 4).all(::isDigit)) return false
        return when (name[5]) {
            '0' -> name[6] in '1'..'9'
            '1' -> name[6] in '0'..'2'
            else -> false
        }
    }

    /** §1: a month file of the log, `AAAA-MM.ndjson`. */
    fun isMonthFile(name: String): Boolean = name.endsWith(".ndjson") && isMonth(name.removeSuffix(".ndjson"))

    /** §1.1: a space id, `^[0-9a-z]{26}$`. */
    fun isSpaceId(value: String): Boolean = value.length == 26 && value.all { isDigit(it) || isLower(it) }

    /** §1.1: whether a reader reads `_remote/<space_id>/<device_id>/<app>/`. */
    fun isReplica(spaceId: String, deviceId: String, app: String): Boolean =
        isSpaceId(spaceId) && isUuid4(deviceId) && isApp(app)

    // §2 one version

    /** An RFC 3339 UTC time with `Z` and 0 to 9 decimals, or null. */
    fun instant(value: String): ItemInstant? = parseInstant(value)

    /** §2: an `http` or `https` URL of up to 8192 bytes without spaces or control characters. */
    fun isUrl(value: String): Boolean {
        if (utf8Size(value) > 8192 || value.any { it.code <= 0x20 || it.code == 0x7F }) return false
        val end = value.indexOf("://")
        if (end < 0 || end + 3 >= value.length) return false
        val scheme = value.substring(0, end)
        return scheme.all { it.code < 0x80 } && scheme.lowercase() in setOf("http", "https")
    }

    /** §2.5 on a parsed value: null when it is a valid version, otherwise the first reason it is not. */
    fun problem(value: JsonValue): String? {
        val doc = value.objectValue ?: return "not_object"
        REQUIRED.firstOrNull { doc[it] == null }?.let { return "missing_$it" }
        val kind = doc["kind"]?.stringValue
        val created = doc["created_at"]?.stringValue?.let(::instant)
        val updated = doc["updated_at"]?.stringValue?.let(::instant)
        return when {
            doc["contract"]?.stringValue != CONTRACT -> "unknown_contract"
            doc["id"]?.stringValue?.let(::isUuid4) != true -> "bad_id"
            doc["app"]?.stringValue?.let(::isApp) != true -> "bad_app"
            kind == null || !isKind(kind) -> "bad_kind"
            safeInteger(doc["rev"], 1) == null -> "bad_rev"
            safeInteger(doc["seq"], 1) == null -> "bad_seq"
            created == null || updated == null -> "bad_time"
            updated < created -> "bad_time_order"
            !optional(doc, "device_id") { it.stringValue?.let(::isUuid4) == true } -> "bad_device_id"
            !optional(doc, "profile_id") { it.stringValue?.let(::isProfileId) == true } -> "bad_profile_id"
            doc["deleted"]?.booleanValue == null -> "bad_deleted"
            doc["privacy"]?.stringValue !in PRIVACY -> "bad_privacy"
            !optional(doc, "title") { isShortText(it, 512) } -> "bad_title"
            !optional(doc, "text", ::isLongText) -> "bad_text"
            !optional(doc, "language") { it.stringValue?.let(::isLanguage) == true } -> "bad_language"
            else -> contentProblem(doc, kind)
        }
    }

    private fun isLongText(value: JsonValue): Boolean {
        val text = value.stringValue ?: return false
        return utf8Size(text) <= MAX_TEXT && text.none { isControl(it, allowLines = true) }
    }

    /** The second half of §2.5, from `tags` on. */
    private fun contentProblem(doc: JsonObject, kind: String): String? {
        val tags = optionalList(doc, "tags")
        if (tags == null || !isTagList(tags)) return "bad_tags"
        val links = optionalList(doc, "links")
        if (links == null || links.size > 64 || !links.all { it.stringValue?.let(::isUrl) == true }) return "bad_links"
        val files = optionalList(doc, "files")
        if (files == null || files.size > 32 || !files.all(::isFile)) return "bad_files"
        val refs = optionalList(doc, "refs")
        if (refs == null || refs.size > 64 || !refs.all(::isRef)) return "bad_refs"
        if (!optional(doc, "source", ::isSource)) return "bad_source"
        val body = doc["body"]?.objectValue ?: return "bad_body"
        if (doc["deleted"]?.booleanValue == true) {
            val empty = listOf("title", "text").all { doc[it]?.isNull ?: true } &&
                tags.isEmpty() && links.isEmpty() && files.isEmpty() && refs.isEmpty() && body.isEmpty
            return if (empty) null else "deleted_with_content"
        }
        return if (isBody(kind, body, files, refs)) null else "bad_body"
    }

    private fun isSource(value: JsonValue): Boolean {
        val source = value.objectValue ?: return false
        return source["trigger"]?.stringValue in TRIGGERS &&
            optional(source, "command") { it.stringValue?.let(::isCommandId) == true }
    }

    /** §2.5 on a line's bytes, without its newline. */
    fun problem(line: ByteArray): String? = read(line).second

    /** A valid version, read from a line; null when §2 says it is not one. */
    fun parse(line: ByteArray): JsonValue? = read(line).first

    private fun read(line: ByteArray): Pair<JsonValue?, String?> {
        if (line.size > MAX_LINE) return null to "too_large"
        if (line.size >= 3 && line[0] == 0xEF.toByte() && line[1] == 0xBB.toByte() && line[2] == 0xBF.toByte()) {
            return null to "bom"
        }
        val value = parseJsonOrNull(line) ?: return null to "not_json"
        val problem = problem(value)
        return (if (problem == null) value else null) to problem
    }

    // §3 the writer's next version

    /**
     * §3: null when the writer may append `new` (a valid version) after `last` (the latest version of the same id, if
     * any) in a folder whose last line has `lastSeq`; otherwise the code it refuses with.
     */
    fun nextProblem(last: JsonValue?, lastSeq: Long, new: JsonValue): String? = when {
        last?.get("deleted")?.booleanValue == true -> "deleted_item"
        new["rev"]?.numberValue?.long != (last?.get("rev")?.numberValue?.long ?: 0L) + 1 -> "bad_rev"
        last != null && new["kind"] != last["kind"] -> "kind_changed"
        last != null && new["created_at"] != last["created_at"] -> "created_at_changed"
        new["seq"]?.numberValue?.long != lastSeq + 1 -> "bad_seq"
        else -> null
    }
}
