package nu9ve.items

import java.io.File
import nu9ve.json.JsonValue
import nu9ve.json.compareCodePoints
import nu9ve.json.parseJsonOrNull

// nu9ve-items-v1 1.1: the replicas of another machine's folders (§1.1), read and joined with the local ones by
// `(app, id)` (§5.1). Only the reading: writing them (§3.2) is not here yet.

/** The `(app, id)` of an element. */
data class ItemKey(val app: String, val id: String) : Comparable<ItemKey> {
    override fun compareTo(other: ItemKey): Int {
        val byApp = compareCodePoints(app, other.app)
        return if (byApp != 0) byApp else compareCodePoints(id, other.id)
    }
}

internal val JsonValue.key: ItemKey get() = ItemKey(this["app"]?.stringValue.orEmpty(), this["id"]?.stringValue.orEmpty())

/** §5.1: the version that wins for an `(app, id)` and the folder it came from. */
data class Winner(val version: JsonValue, val from: String)

data class Joined(val winners: Map<ItemKey, Winner>, val conflicts: Int)

/**
 * §5.1: joins folders, given as path and latest versions, by `(app, id)`: the higher `rev` wins; with the same `rev`,
 * the local folder and then the replica first in byte order of its path. The same `rev` with other content counts as
 * a conflict.
 */
fun Items.join(folders: List<Pair<String, List<JsonValue>>>): Joined {
    val order = folders.sortedWith { a, b ->
        val remoteA = '/' in a.first
        val remoteB = '/' in b.first
        if (remoteA != remoteB) remoteA.compareTo(remoteB) else compareCodePoints(a.first, b.first)
    }
    val best = HashMap<ItemKey, Winner>()
    var conflicts = 0
    for ((path, versions) in order) {
        for (doc in versions) {
            val seen = best[doc.key]
            val rev = doc["rev"]?.numberValue?.long ?: 0L
            val seenRev = seen?.version?.get("rev")?.numberValue?.long ?: 0L
            if (seen == null || rev > seenRev) {
                best[doc.key] = Winner(doc, path)
            } else if (rev == seenRev && doc != seen.version) {
                conflicts += 1
            }
        }
    }
    return Joined(best, conflicts)
}

/** One folder under the root: an app's own (without `spaceId`) or a replica, with its `replica.json` if valid. */
data class Source(
    val path: String,
    val app: String,
    val directory: File,
    val folder: Folder,
    val spaceId: String? = null,
    val deviceId: String? = null,
    val replica: JsonValue? = null,
) {
    val isRemote: Boolean get() = spaceId != null
}

private fun replicaState(directory: File, spaceId: String, deviceId: String, app: String): JsonValue? {
    val state = readCapped(File(directory, "replica.json"), 64 * 1024)?.let(::parseJsonOrNull) ?: return null
    val expected = mapOf(
        "contract" to Items.REPLICA_CONTRACT, "space_id" to spaceId, "device_id" to deviceId, "app" to app,
    )
    return state.takeIf { expected.all { (key, value) -> state[key]?.stringValue == value } }
}

/**
 * §1.1: every folder under the root, the apps' own first and then the replicas, each in byte order of its path. Names
 * that are not app names, space ids or UUID 4, and links, are skipped.
 */
fun Items.readSources(root: File): List<Source> {
    val sources = ArrayList<Source>()
    for (own in subdirectories(root).filter { isApp(it.name) }) {
        sources.add(Source(own.name, own.name, own, readDirectory(own, own.name)))
    }
    for (space in subdirectories(File(root, REMOTE))) {
        for (device in subdirectories(space)) {
            for (copy in subdirectories(device).filter { isReplica(space.name, device.name, it.name) }) {
                sources.add(
                    Source(
                        path = "$REMOTE/${space.name}/${device.name}/${copy.name}",
                        app = copy.name,
                        directory = copy,
                        folder = readDirectory(copy, copy.name),
                        spaceId = space.name,
                        deviceId = device.name,
                        replica = replicaState(copy, space.name, device.name, copy.name),
                    ),
                )
            }
        }
    }
    return sources
}

/**
 * §4, §5 and §5.1: every app folder under the root, by app, each joined with the replicas of that app (§1.1). A joined
 * folder keeps the `seq` and month of the local folder (none without one) and adds up the invalid lines and conflicts
 * of all, those between folders too. [readSources] gives each folder apart.
 */
fun Items.readRoot(root: File): Map<String, Folder> = readSources(root).groupBy { it.app }.mapValues { (_, group) ->
    val local = group.firstOrNull { !it.isRemote }?.folder
    val joined = join(group.map { it.path to it.folder.versions })
    Folder(
        items = joined.winners.entries.associate { (key, winner) -> key.id to winner.version },
        seq = local?.seq ?: 0L,
        month = local?.month,
        invalid = group.sumOf { it.folder.invalid },
        conflicts = group.sumOf { it.folder.conflicts } + joined.conflicts,
    )
}
