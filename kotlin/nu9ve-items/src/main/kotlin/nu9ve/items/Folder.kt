package nu9ve.items

import java.io.File
import java.io.IOException
import java.nio.file.Files
import java.nio.file.LinkOption
import java.nio.file.attribute.BasicFileAttributes
import nu9ve.json.JsonValue
import nu9ve.json.compareCodePoints
import nu9ve.json.parseJsonOrNull

/** A month file is read up to this size; a bigger one is skipped (§9: compaction comes before that). */
private const val MAX_MONTH = 512 * 1024 * 1024
private const val MAX_SAFE = (1L shl 53) - 1

/**
 * What reading one folder gives (§4): the latest version of each id (deleted ones too), the last `seq` seen, the last
 * month written, and how many lines were skipped or were same-rev conflicts.
 */
data class Folder(
    val items: Map<String, JsonValue> = emptyMap(),
    val seq: Long = 0,
    val month: String? = null,
    val invalid: Int = 0,
    val conflicts: Int = 0,
) {
    /** The versions in id order. */
    val versions: List<JsonValue> get() = items.keys.sorted().map { items.getValue(it) }
}

private class Index(val seq: Long, val month: String?, val items: List<JsonValue>)

/** §4.1: the parsed index of [app], or null when it is discarded. */
private fun parseIndex(app: String, bytes: ByteArray): Index? {
    if (bytes.size > Items.MAX_INDEX) return null
    val index = parseJsonOrNull(bytes) ?: return null
    if (index["contract"]?.stringValue != Items.CONTRACT || index["app"]?.stringValue != app) return null
    val seq = index["seq"]?.numberValue?.long?.takeIf { it in 0..MAX_SAFE } ?: return null
    val items = index["items"]?.arrayValue ?: return null
    val month = index["log_month"]?.stringValue
    if (seq == 0L) {
        val fresh = index["log_month"]?.isNull ?: true
        return if (fresh && items.isEmpty()) Index(0, null, items) else null
    }
    if (month == null || !Items.isMonth(month)) return null
    val valid = items.all { Items.problem(it) == null && it["app"]?.stringValue == app && it.seq <= seq }
    return if (valid) Index(seq, month, items) else null
}

// Only for valid versions.
private val JsonValue.id: String get() = this["id"]!!.stringValue!!
private val JsonValue.rev: Long get() = this["rev"]!!.numberValue!!.long!!
private val JsonValue.seq: Long get() = this["seq"]!!.numberValue!!.long!!

/** §4: one folder of [app] from its index (if any) and its month files (name → bytes). */
fun Items.readFolder(app: String, index: ByteArray?, logs: Map<String, ByteArray>): Folder {
    val start = index?.let { parseIndex(app, it) }
    val items = HashMap<String, JsonValue>()
    start?.items?.forEach { items[it.id] = it }
    val fromSeq = start?.seq ?: 0L
    val fromMonth = start?.month
    var seq = fromSeq
    var month = fromMonth
    var invalid = 0
    var conflicts = 0
    for (name in logs.keys.filter(Items::isMonthFile).sorted()) {
        if (fromMonth != null && name.take(7) < fromMonth) continue
        for (line in lines(logs.getValue(name))) {
            val doc = parse(line)
            if (doc == null || doc["app"]?.stringValue != app) {
                invalid += 1
                continue
            }
            month = name.take(7)
            seq = maxOf(seq, doc.seq)
            if (doc.seq <= fromSeq) continue
            val seen = items[doc.id]
            if (seen != null && doc.rev < seen.rev) continue
            if (seen != null && doc.rev == seen.rev) {
                if (doc != seen) conflicts += 1
                if (doc.seq <= seen.seq) continue
            }
            items[doc.id] = doc
        }
    }
    return Folder(items, seq, month, invalid, conflicts)
}

/** The lines of a file without their newlines; the empty ones are left out. */
internal fun lines(bytes: ByteArray): Sequence<ByteArray> = sequence {
    var start = 0
    while (start < bytes.size) {
        var end = start
        while (end < bytes.size && bytes[end] != NEWLINE) end += 1
        if (end > start) yield(bytes.copyOfRange(start, end))
        start = end + 1
    }
}

internal const val NEWLINE: Byte = 0x0A

private fun attributes(file: File): BasicFileAttributes? = try {
    Files.readAttributes(file.toPath(), BasicFileAttributes::class.java, LinkOption.NOFOLLOW_LINKS)
} catch (_: IOException) {
    null
}

/** A regular file (never through a link) up to [max] bytes; null when it is not one or is bigger. */
internal fun readCapped(file: File, max: Int): ByteArray? {
    val found = attributes(file) ?: return null
    if (!found.isRegularFile || found.size() > max) return null
    return try {
        Files.readAllBytes(file.toPath()).takeIf { it.size <= max }
    } catch (_: IOException) {
        null
    }
}

/** The folders directly inside, never through a link, in byte order of their names. */
internal fun subdirectories(directory: File): List<File> =
    directory.listFiles().orEmpty()
        .filter { attributes(it)?.isDirectory == true }
        .sortedWith { a, b -> compareCodePoints(a.name, b.name) }

internal fun readDirectory(directory: File, app: String): Folder {
    val index = readCapped(File(directory, "index.json"), Items.MAX_INDEX)
    val logs = HashMap<String, ByteArray>()
    for (name in File(directory, "log").list().orEmpty().filter(Items::isMonthFile)) {
        readCapped(File(directory, "log/$name"), MAX_MONTH)?.let { logs[name] = it }
    }
    return Items.readFolder(app, index, logs)
}

/** §4: the folder of [app] under the root of §1. */
fun Items.readApp(root: File, app: String): Folder = readDirectory(File(root, app), app)
