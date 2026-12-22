package nu9ve.items

import java.io.File
import nu9ve.json.JsonArray
import nu9ve.json.JsonValue
import nu9ve.json.json
import nu9ve.json.jsonObject
import nu9ve.json.parseJson
import org.junit.Assert.assertEquals
import org.junit.Test

/** nu9ve-items-v1 against data/items-examples-v1.json: the same cases as the Rust crate and the Swift module. */
class ExamplesTest {
    private val examples = parseJson(File(System.getProperty("nu9ve.data"), "items-examples-v1.json").readBytes())

    private fun cases(key: String) = examples[key]!!.arrayValue!!

    private fun JsonValue.text(key: String) = this[key]!!.stringValue!!

    private fun JsonValue.int(key: String) = this[key]!!.numberValue!!.long!!.toInt()

    @Test
    fun foldersFollowTheExamples() {
        for (case in cases("folders")) {
            val environment = case["env"]!!.objectValue!!.members.mapValues { it.value.stringValue!! }
            val directory = Items.directory(case.text("platform") == "windows", environment, case["qa_root"]?.stringValue)
            assertEquals(case.toString(), case["dir"]?.stringValue, directory)
        }
    }

    @Test
    fun onlyAppFoldersMonthFilesAndReplicasAreListed() {
        for (case in cases("names")) {
            val name = case.text("name")
            val listed = if (case.text("kind") == "app") Items.isApp(name) else Items.isMonthFile(name)
            assertEquals(name, case["listed"]!!.booleanValue, listed)
        }
        for (case in cases("replica_paths")) {
            val listed = Items.isReplica(case.text("space_id"), case.text("device_id"), case.text("app"))
            assertEquals(case.toString(), case["listed"]!!.booleanValue, listed)
        }
    }

    @Test
    fun everyVersionGetsItsProblem() {
        for (case in cases("records")) {
            val line = case.text("text").replace("@PAD@", "a".repeat(case.int("pad")))
            assertEquals(case.text("name"), case["problem"]?.stringValue, Items.problem(line.toByteArray()))
        }
    }

    @Test
    fun theWriterAcceptsTheNextVersionAsTheExamplesSay() {
        for (case in cases("next")) {
            val last = case["last"]?.takeUnless { it.isNull }
            val problem = Items.nextProblem(last, case["last_seq"]!!.numberValue!!.long!!, case["new"]!!)
            assertEquals(case.text("name"), case["problem"]?.stringValue, problem)
        }
    }

    @Test
    fun aFolderReadsAsTheExamplesSay() {
        for (case in cases("reads")) {
            val logs = case["logs"]!!.objectValue!!.members.mapValues { it.value.stringValue!!.toByteArray() }
            val folder = Items.readFolder(case.text("app"), case["index"]?.stringValue?.toByteArray(), logs)
            val name = case.text("name")
            val read = folder.versions.map { version ->
                jsonObject(*listOf("id", "rev", "seq", "deleted").map { it to version[it] }.toTypedArray())
            }
            assertEquals(name, case["items"], JsonArray(read))
            assertEquals(name, case.int("invalid"), folder.invalid)
            assertEquals(name, case.int("conflicts"), folder.conflicts)
        }
    }

    @Test
    fun viewsWithAnnotationsMatchTheExamples() {
        for (case in cases("resolves")) {
            val versions = case["folders"]!!.objectValue!!.members.values.flatMap { it.arrayValue!! }
            val views = Items.resolve(versions).map { view ->
                jsonObject(
                    "app" to view.app,
                    "id" to view.id,
                    "kind" to view.kind,
                    "title" to view.title,
                    "tags" to view.tags,
                    "done" to view.done,
                    "pinned" to view.pinned,
                    "project" to view.project,
                    "annotated_by" to view.annotatedBy.map { mapOf("app" to it.app, "id" to it.id) },
                )
            }
            assertEquals(case.text("name"), case["views"], JsonArray(views))
        }
    }

    @Test
    fun replicasJoinTheLocalFoldersByAppAndId() {
        for (case in cases("joins")) {
            val folders = case["folders"]!!.arrayValue!!.map { it.text("path") to it["items"]!!.arrayValue!! }
            val joined = Items.join(folders)
            val items = joined.winners.entries.sortedBy { it.key }.map { (_, winner) ->
                val version = winner.version
                val kept = listOf("app", "id", "rev", "deleted").map { it to version[it] }
                jsonObject(*kept.toTypedArray()).with("from", json(winner.from))
            }
            assertEquals(case.text("name"), case["items"], JsonArray(items))
            assertEquals(case.text("name"), case.int("conflicts"), joined.conflicts)
        }
    }
}
