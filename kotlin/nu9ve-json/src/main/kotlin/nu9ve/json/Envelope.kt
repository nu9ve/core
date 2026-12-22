package nu9ve.json

/** An error with a stable `snake_case` code the program compares and a message for people (contract §9). */
class CodedException(val code: String, message: String) : Exception(message) {
    override fun toString(): String = "$code: $message"
}

/** The one-line response envelope: `{id, ok: true, data}`. */
fun okEnvelope(id: JsonValue, data: JsonValue): JsonObject = jsonObject("id" to id, "ok" to true, "data" to data)

/** `{id, ok: false, error: {code, message}}`. */
fun errorEnvelope(id: JsonValue, error: CodedException): JsonObject = jsonObject(
    "id" to id,
    "ok" to false,
    "error" to jsonObject("code" to error.code, "message" to error.message),
)
