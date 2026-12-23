package nu9ve.drawlist.canvas

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.ColorSpace
import android.graphics.HardwareRenderer
import android.graphics.PixelFormat
import android.graphics.RenderNode
import android.hardware.HardwareBuffer
import android.media.ImageReader

/** What a view would show: the same drawing through the GPU, read back. */
internal fun paintOnGpu(width: Int, height: Int, draw: (Canvas) -> Unit): Bitmap {
    val usage = HardwareBuffer.USAGE_GPU_COLOR_OUTPUT or HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE
    ImageReader.newInstance(width, height, PixelFormat.RGBA_8888, 1, usage).use { reader ->
        val node = RenderNode("draw list").apply { setPosition(0, 0, width, height) }
        draw(node.beginRecording())
        node.endRecording()
        val renderer = HardwareRenderer().apply {
            isOpaque = false
            setContentRoot(node)
            setSurface(reader.surface)
        }
        try {
            val result = renderer.createRenderRequest().setWaitForPresent(true).syncAndDraw()
            check(result == HardwareRenderer.SYNC_OK) { "The GPU did not draw: $result" }
            return reader.acquireNextImage().use { image ->
                val buffer = checkNotNull(image.hardwareBuffer)
                val shown = checkNotNull(Bitmap.wrapHardwareBuffer(buffer, ColorSpace.get(ColorSpace.Named.SRGB)))
                shown.copy(Bitmap.Config.ARGB_8888, false).also { buffer.close() }
            }
        } finally {
            renderer.destroy()
        }
    }
}
