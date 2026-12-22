package nu9ve.items

import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.channels.FileChannel
import java.nio.file.FileSystems
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.nio.file.StandardCopyOption.REPLACE_EXISTING
import java.nio.file.StandardOpenOption
import java.nio.file.attribute.FileAttribute
import java.nio.file.attribute.PosixFilePermissions
import nu9ve.json.uid

/** Files only their owner reads: folders `0700` and files `0600` (§1) where the system has those permissions. */
object PrivateFiles {
    private val posix = "posix" in FileSystems.getDefault().supportedFileAttributeViews()

    private fun mode(text: String): Array<FileAttribute<*>> =
        if (posix) arrayOf(PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString(text))) else emptyArray()

    /** Creates the folder and its missing parents. */
    @Throws(IOException::class)
    fun createDirectories(directory: File) {
        if (!directory.isDirectory) Files.createDirectories(directory.toPath(), *mode("rwx------"))
    }

    /** Replaces the file whole or not at all: a sibling temporary, `fsync` and rename. */
    @Throws(IOException::class)
    fun write(file: File, bytes: ByteArray) {
        val temporary = File(file.parentFile, ".${file.name}.${uid()}.tmp").toPath()
        try {
            open(temporary, StandardOpenOption.CREATE_NEW, StandardOpenOption.WRITE).use { channel ->
                writeAll(channel, bytes)
                channel.force(true)
            }
            Files.move(temporary, file.toPath(), ATOMIC_MOVE, REPLACE_EXISTING)
        } finally {
            Files.deleteIfExists(temporary)
        }
    }

    internal fun open(path: Path, vararg options: StandardOpenOption): FileChannel =
        FileChannel.open(path, options.toSet(), *mode("rw-------"))

    internal fun writeAll(channel: FileChannel, bytes: ByteArray) {
        val buffer = ByteBuffer.wrap(bytes)
        while (buffer.hasRemaining()) channel.write(buffer)
    }
}
