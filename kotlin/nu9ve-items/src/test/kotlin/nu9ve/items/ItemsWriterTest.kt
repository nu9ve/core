package nu9ve.items

import java.io.File
import java.nio.file.Files
import java.nio.file.attribute.PosixFilePermissions
import nu9ve.json.JsonObject
import nu9ve.json.JsonValue
import nu9ve.json.canonicalText
import nu9ve.json.jsonObject
import nu9ve.json.parseJson
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class ItemsWriterTest {
    @get:Rule val folder = TemporaryFolder()

    private val root get() = folder.root
    private val typed = jsonObject("privacy" to "personal", "text" to "secreto", "body" to mapOf("input" to "typed"))
    private val idea = jsonObject("privacy" to "personal", "title" to "otra", "body" to JsonObject.EMPTY)

    private val JsonValue.id get() = this["id"]!!.stringValue!!

    private fun JsonValue.long(key: String) = this[key]!!.numberValue!!.long

    private fun log(writer: ItemsWriter) = File(writer.directory, "log").listFiles()!!.joinToString("") { it.readText() }

    @Test
    fun createsUpdatesDeletesAndPurges() {
        val writer = ItemsWriter(root, "example-app")
        val note = writer.create("note", typed)
        assertEquals(listOf(1L, 1L), listOf(note.long("rev"), note.long("seq")))
        assertEquals(note["created_at"], note["updated_at"])

        val second = writer.update(note.id, jsonObject("tags" to listOf("voz")))
        assertEquals(listOf(2L, 2L), listOf(second.long("rev"), second.long("seq")))
        assertEquals("secreto", second["text"]?.stringValue)
        assertEquals(3L, writer.create("idea", idea).long("seq"))

        // A reader that only sees the log gets the same as one that uses the index.
        val indexed = writer.read()
        assertTrue(File(writer.directory, "index.json").delete())
        assertEquals(indexed, Items.readApp(root, "example-app"))

        assertEquals(true, writer.delete(note.id)["deleted"]?.booleanValue)
        assertFalse("the purge leaves no text behind", "secreto" in log(writer))
        assertEquals("the tombstone and the idea", 2, log(writer).lines().count { it.isNotEmpty() })

        val refused = assertThrows(ItemsWriterException.Refused::class.java) { writer.update(note.id, typed) }
        assertEquals("deleted_item", refused.code)
        assertThrows(ItemsWriterException.Unknown::class.java) {
            writer.update("6f0c2a4e-9b1d-4c3a-8e5f-0a1b2c3d4e5f", typed)
        }
        val invalid = assertThrows(ItemsWriterException.Invalid::class.java) {
            writer.create("note", typed.with("body", JsonObject.EMPTY))
        }
        assertEquals("bad_body", invalid.code)
        assertEquals(listOf("otra"), Items.resolve(Items.readRoot(root).values.flatMap { it.versions }).map { it.title })
    }

    @Test
    fun aLineCutHalfwayDoesNotTakeTheNextOneWithIt() {
        val writer = ItemsWriter(root, "example-app")
        writer.create("idea", idea)
        File(writer.directory, "log").listFiles()!!.single().appendText("{\"contract\":\"nu9ve-it")
        val next = writer.create("idea", idea)
        assertTrue(File(writer.directory, "index.json").delete())
        val read = writer.read()
        assertNotNull(read.items[next.id])
        assertEquals(listOf(2, 1), listOf(read.items.size, read.invalid))
    }

    @Test
    fun threadsTakeTurns() {
        val writers = List(4) { ItemsWriter(root, "example-app") }
        writers.map { writer -> Thread { repeat(10) { writer.create("idea", idea) } }.apply { start() } }.forEach { it.join() }
        val read = writers[0].read()
        assertEquals(listOf(40L, 40L, 0L), listOf(read.items.size.toLong(), read.seq, read.invalid.toLong()))
    }

    @Test
    fun foldersAndFilesArePrivate() {
        val writer = ItemsWriter(root, "example-app")
        writer.create("idea", idea)
        fun mode(file: File) = PosixFilePermissions.toString(Files.getPosixFilePermissions(file.toPath()))
        assertEquals("rwx------", mode(writer.directory))
        assertEquals("rw-------", mode(File(writer.directory, "index.json")))
        assertEquals("rw-------", mode(File(writer.directory, "log").listFiles()!!.single()))
    }

    @Test
    fun aReplicaOnDiskIsReadAndJoinedAndNeverAnApp() {
        val mine = ItemsWriter(root, "example-app").create("note", typed)
        val space = "k7q2m9x4b8c1d5f6g0h3j7n2p4"
        val phone = "8a1f2b3c-4d5e-4f60-8a71-b2c3d4e5f607"
        val examples = parseJson(File(System.getProperty("nu9ve.data"), "items-examples-v1.json").readBytes())
        val both = "a local folder and a replica of the same app"
        val case = examples["joins"]!!.arrayValue!!.first { it["name"]?.stringValue == both }
        val theirs = case["folders"]!![1]!!["items"]!![0]!!
        val replica = File(root, "_remote/$space/$phone/example-app")
        assertTrue(File(replica, "log").mkdirs())
        File(replica, "log/2026-12.ndjson").writeText(theirs.canonicalText + "\n")
        val state = jsonObject(
            "contract" to Items.REPLICA_CONTRACT,
            "space_id" to space,
            "device_id" to phone,
            "app" to "example-app",
            "writer" to mapOf("name" to "iPhone"),
        )
        File(replica, "replica.json").writeText(state.canonicalText)
        assertTrue(File(root, "_remote/BAD/$phone/example-app/log").mkdirs())

        val folders = Items.readRoot(root)
        assertEquals(setOf("example-app"), folders.keys)
        assertEquals(setOf(mine.id, theirs.id), folders.getValue("example-app").items.keys)
        val sources = Items.readSources(root)
        assertEquals(listOf(false, true), sources.map { it.isRemote })
        assertEquals("iPhone", sources[1].replica!!["writer"]!!["name"]?.stringValue)
    }
}
