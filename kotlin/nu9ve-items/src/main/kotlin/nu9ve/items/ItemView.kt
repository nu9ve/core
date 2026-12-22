package nu9ve.items

import nu9ve.json.JsonValue

/** §5: what a reader shows of an element after its annotations. */
data class ItemView(
    val app: String,
    val id: String,
    val kind: String,
    val title: String?,
    val tags: List<String>,
    val done: Boolean,
    val pinned: Boolean,
    val project: String?,
    val annotatedBy: List<ItemKey>,
    /** The element's latest version. */
    val version: JsonValue,
)

private fun strings(value: JsonValue?): List<String> = value?.arrayValue.orEmpty().mapNotNull { it.stringValue }

private val JsonValue.updated: ItemInstant
    get() = this["updated_at"]?.stringValue?.let(::parseInstant) ?: ItemInstant(0, 0)

/**
 * §5: the views of every visible element that is not an annotation, by `(app, id)`, from the latest versions of
 * several folders.
 */
fun Items.resolve(versions: Iterable<JsonValue>): List<ItemView> {
    val items = versions.associateBy { it.key }
    val live = items.values.filter { it["deleted"]?.booleanValue != true }
    val (annotations, elements) = live.partition { it["kind"]?.stringValue == "annotation" }
    val byTarget = annotations.groupBy { note ->
        note["refs"]?.arrayValue.orEmpty().firstOrNull { it["rel"]?.stringValue == "annotates" }?.get("target")?.key
    }
    return elements.sortedBy { it.key }.map { doc ->
        val applied = byTarget[doc.key].orEmpty().sortedWith(compareBy<JsonValue>({ it.updated }, { it.key }))
        view(doc, applied)
    }
}

private fun view(doc: JsonValue, annotations: List<JsonValue>): ItemView {
    var title = doc["title"]?.stringValue
    var tags = strings(doc["tags"])
    var done = false
    var pinned = false
    var project: String? = null
    for (note in annotations) {
        val set = note["body"]?.get("set") ?: continue
        set["title"]?.let { title = it.stringValue }
        set["done"]?.booleanValue?.let { done = it }
        set["pinned"]?.booleanValue?.let { pinned = it }
        set["project"]?.let { project = it.stringValue }
        val kept = tags - strings(set["tags_remove"]).toSet()
        tags = kept + strings(set["tags_add"]).distinct().filter { it !in kept }
    }
    val key = doc.key
    val kind = doc["kind"]?.stringValue.orEmpty()
    return ItemView(key.app, key.id, kind, title, tags, done, pinned, project, annotations.map { it.key }, doc)
}
