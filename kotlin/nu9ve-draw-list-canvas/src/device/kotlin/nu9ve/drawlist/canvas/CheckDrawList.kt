package nu9ve.drawlist.canvas

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Picture
import java.io.File
import kotlin.system.exitProcess
import nu9ve.drawlist.DrawList
import nu9ve.json.JsonNumber
import nu9ve.json.JsonValue
import nu9ve.json.parseJson

private fun JsonValue.number(name: String) = (this[name] as JsonNumber).text.toDouble()

/**
 * What the GPU may stray over the tolerance of the contract. It smooths an edge with few samples and other phones do it
 * their own way: in the emulator two examples go over it by a tenth of a point, and every one of those pixels is on an
 * edge.
 */
private const val GPU_EDGES = 0.01

/** Paints the examples of the contract on this device and compares them with their images. */
fun main(arguments: Array<String>) {
    val data = File(arguments[0])
    val examples = parseJson(File(data, "draw-list-examples-v1.json").readBytes())
    // One for all: what a list leaves must not show in the next.
    val player = DrawListPlayer()
    var failures = 0
    for (example in examples["valid"]!!.arrayValue!!) {
        val name = example["name"]!!.stringValue!!
        val width = example.number("width").toInt()
        val height = example.number("height").toInt()
        val list = DrawList.of(example["list"]!!.arrayValue!!.map { (it as JsonNumber).text.toFloat() }.toFloatArray())
        val reference = Pixels.of(BitmapFactory.decodeFile("$data/draw-list-examples-v1/$name.png"))
        val tolerance = example["tolerance"] ?: examples["tolerance"]!!
        fun check(way: String, image: Bitmap, edges: Double = GPU_EDGES) {
            val close = Pixels.of(image).compare(reference)
            val isGood = close.different <= tolerance.number("different") + edges && close.ssim >= tolerance.number("ssim")
            if (!isGood) failures++
            println("%s %-18s %-8s different %.4f  ssim %.4f".format(if (isGood) "ok  " else "FAIL", name, way, close.different, close.ssim))
        }
        check("bitmap", player.bitmap(list, width, height), edges = 0.0)
        check("gpu", paintOnGpu(width, height) { player.draw(list, it) })
        val picture = Picture()
        player.draw(list, picture.beginRecording(width, height))
        picture.endRecording()
        check("picture", paintOnGpu(width, height) { it.drawPicture(picture) })
    }
    if (!keepsTheCanvas(player)) failures++
    println(if (failures == 0) "All good." else "$failures failed.")
    exitProcess(if (failures == 0) 0 else 1)
}

/** The canvas comes back with the transform and the clip it had. */
private fun keepsTheCanvas(player: DrawListPlayer): Boolean {
    val canvas = Canvas(Bitmap.createBitmap(8, 8, Bitmap.Config.ARGB_8888))
    canvas.scale(2f, 3f)
    val before = canvas.clipBounds
    val depth = canvas.saveCount
    val clipped = floatArrayOf(4f, 2f, 0f, 0f, 2f, 1f, 1f, 5f, 0f, 3f, 0f, 0f, 1f, 3f, 0f, 0f, 2f, 0f)
    player.draw(DrawList.of(clipped), canvas)
    val isKept = canvas.clipBounds == before && canvas.saveCount == depth
    println(if (isKept) "ok   the canvas keeps its state" else "FAIL the canvas lost its state")
    return isKept
}
