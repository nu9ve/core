package nu9ve.items

import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.channels.FileChannel
import java.nio.file.StandardOpenOption.CREATE
import java.nio.file.StandardOpenOption.READ
import java.nio.file.StandardOpenOption.WRITE
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import java.util.concurrent.locks.ReentrantLock
import nu9ve.json.JsonArray
import nu9ve.json.JsonObject
import nu9ve.json.JsonValue
import nu9ve.json.canonicalBytes
import nu9ve.json.jsonArray
import nu9ve.json.jsonObject
import nu9ve.json.parseJsonOrNull
import nu9ve.json.uid

/** Why a write did not happen. */
sealed class ItemsWriterException(message: String, cause: Throwable? = null) : Exception(message, cause) {
    /** The version is not valid (§2.5), with its code. */
    class Invalid(val code: String) : ItemsWriterException("invalid: $code")

    /** The writer refused it (§3): `bad_rev`, `kind_changed`, `created_at_changed`, `bad_seq`, `deleted_item`. */
    class Refused(val code: String) : ItemsWriterException("refused: $code")

    /** No element with that id in this folder. */
    class Unknown(val id: String) : ItemsWriterException("unknown id")

    class Io(message: String, cause: Throwable? = null) : ItemsWriterException(message, cause)
}

/**
 * The writer of `items/<app>/` (nu9ve-items-v1 §3). Every write takes the folder's lock and rereads the folder first,
 * so two processes of the same app never interleave. Blocking: call it off the main thread.
 *
 * The lock is Java's, `fcntl` on Unix, which does not see the `flock` of the Swift and Rust writers: all the writers
 * of one app's folder have to use the same piece.
 */
class ItemsWriter(root: File, val app: String) {
    val directory = File(root, app)

    init {
        if (!Items.isApp(app)) throw ItemsWriterException.Invalid("bad_app")
        io("create folders") {
            for (folder in listOf(root, directory, File(directory, "log"))) PrivateFiles.createDirectories(folder)
        }
    }

    /** The folder as it is now (§4). */
    fun read(): Folder = readDirectory(directory, app)

    /**
     * A new element of [kind]. [fields] carries the rest of §2 (`privacy`, `text`, `body`…); the writer sets
     * `contract`, `id`, `app`, `kind`, `rev`, `seq`, `created_at`, `updated_at` and `deleted`.
     */
    fun create(kind: String, fields: JsonObject): JsonValue {
        val made = jsonObject("id" to uid(), "kind" to kind, "created_at" to now())
        return write(fields.with(made.members), null)
    }

    /** A new version of [id]: its latest version with [changes] set on top (a null clears an optional field). */
    fun update(id: String, changes: JsonObject): JsonValue = write(changes, id)

    /** Deletes [id] (§3.1): a version without content, then the purge of its earlier versions. */
    fun delete(id: String): JsonValue = write(DELETED, id)

    private fun write(fields: JsonObject, id: String?): JsonValue = locked {
        val folder = read()
        val last = id?.let { folder.items[it] ?: throw ItemsWriterException.Unknown(it) }
        // §3: a deleted id does not come back, whatever the new version says.
        if (last?.get("deleted")?.booleanValue == true) throw ItemsWriterException.Refused("deleted_item")
        val now = now()
        val value = version(fields, last, folder.seq + 1, now)
        Items.problem(value)?.let { throw ItemsWriterException.Invalid(it) }
        Items.nextProblem(last, folder.seq, value)?.let { throw ItemsWriterException.Refused(it) }
        val line = value.canonicalBytes
        if (line.size > Items.MAX_LINE) throw ItemsWriterException.Invalid("too_large")
        // §3: the month of the write, never going back.
        val month = maxOf(folder.month.orEmpty(), now.take(7))
        io("append to $month") { append(File(directory, "log/$month.ndjson"), line) }
        val written = value["id"]!!.stringValue!!
        val after = Folder(folder.items + (written to value), folder.seq + 1, month)
        if (value["deleted"]?.booleanValue == true) io("purge") { purge(written, after.seq) }
        // The line already counts: a failed index only makes the next reader read more of the log.
        try {
            writeIndex(after)
        } catch (_: IOException) {
        }
        value
    }

    private fun version(fields: JsonObject, last: JsonValue?, seq: Long, now: String): JsonObject {
        val base = (last?.objectValue ?: jsonObject("deleted" to false)).with(fields.members)
        // §2: `updated_at` is never before `created_at`, not even when the clock was set back.
        val created = base["created_at"]?.stringValue
        val early = created != null && compareValues(Items.instant(now), Items.instant(created)) < 0
        return base.with(
            jsonObject(
                "contract" to Items.CONTRACT,
                "app" to app,
                "rev" to (last?.get("rev")?.numberValue?.long ?: 0L) + 1,
                "seq" to seq,
                "updated_at" to if (last == null || early) created else now,
            ).members,
        )
    }

    /**
     * Adds the line with its newline and `fsync`. If the disk fills up halfway the file goes back to its size, and if
     * the machine died halfway through an earlier line, this one starts on its own.
     */
    private fun append(file: File, line: ByteArray) {
        PrivateFiles.open(file.toPath(), CREATE, READ, WRITE).use { channel ->
            val size = channel.size()
            val broken = size > 0 && lastByte(channel, size) != NEWLINE
            channel.position(size)
            try {
                PrivateFiles.writeAll(channel, (if (broken) byteArrayOf(NEWLINE) else byteArrayOf()) + line + NEWLINE)
                channel.force(true)
            } catch (error: IOException) {
                channel.truncate(size)
                throw error
            }
        }
    }

    private fun lastByte(channel: FileChannel, size: Long): Byte {
        val buffer = ByteBuffer.allocate(1)
        channel.read(buffer, size - 1)
        return buffer.array()[0]
    }

    /** §3.1: rewrites each month with earlier versions of [id], without them. */
    private fun purge(id: String, tombstone: Long) {
        val log = File(directory, "log")
        for (name in log.list().orEmpty().filter(Items::isMonthFile)) {
            val file = File(log, name)
            val all = lines(file.readBytes()).toList()
            val kept = all.filterNot { line ->
                val doc = parseJsonOrNull(line)
                doc?.get("id")?.stringValue == id && (doc["seq"]?.numberValue?.long ?: tombstone) < tombstone
            }
            if (kept.size == all.size) continue
            val bytes = ByteArray(kept.sumOf { it.size + 1 })
            var at = 0
            for (line in kept) {
                line.copyInto(bytes, at)
                at += line.size + 1
                bytes[at - 1] = NEWLINE
            }
            PrivateFiles.write(file, bytes)
        }
    }

    private fun writeIndex(folder: Folder) {
        val index = jsonObject(
            "contract" to Items.CONTRACT,
            "app" to app,
            "seq" to folder.seq,
            "log_month" to folder.month,
            "items" to JsonArray(folder.versions),
        )
        PrivateFiles.write(File(directory, "index.json"), index.canonicalBytes)
    }

    /** Runs [block] with the writer's lock, waiting up to five seconds. */
    private fun <T> locked(block: () -> T): T {
        // The file's lock is per process, so the threads of this one take turns here first.
        val threads = LOCKS.getOrPut(io("resolve folder") { directory.canonicalPath }) { ReentrantLock() }
        val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(5)
        if (!threads.tryLock(5, TimeUnit.SECONDS)) throw busy()
        try {
            val channel = io("open writer.lock") {
                PrivateFiles.open(File(directory, "writer.lock").toPath(), CREATE, READ, WRITE)
            }
            // Closing the channel releases the lock.
            return channel.use {
                while (io("writer.lock") { channel.tryLock() } == null) {
                    if (System.nanoTime() >= deadline) throw busy()
                    Thread.sleep(10)
                }
                block()
            }
        } finally {
            threads.unlock()
        }
    }

    private fun busy() = ItemsWriterException.Io("writer.lock is held by another writer")

    private inline fun <T> io(what: String, block: () -> T): T = try {
        block()
    } catch (error: IOException) {
        throw ItemsWriterException.Io(what, error)
    }

    private companion object {
        val LOCKS = ConcurrentHashMap<String, ReentrantLock>()

        val DELETED = jsonObject(
            "deleted" to true,
            "title" to null,
            "text" to null,
            "tags" to jsonArray(),
            "links" to jsonArray(),
            "files" to jsonArray(),
            "refs" to jsonArray(),
            "source" to null,
            "body" to JsonObject.EMPTY,
        )
    }
}
