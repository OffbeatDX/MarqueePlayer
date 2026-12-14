package com.offbeatdx.marquee.player.playback

import android.content.Context
import com.offbeatdx.marquee.core.library.SafeFile
import com.offbeatdx.marquee.core.playback.SavedQueue
import com.offbeatdx.marquee.player.diag.AppLog
import java.io.File
import java.util.concurrent.atomic.AtomicLong

/**
 * The queue, index and position in the app's private files; replaced atomically on each save.
 * Each snapshot or clear carries a sequence number from [nextSeq], so an older save finishing late
 * on an IO thread never overwrites a newer one (such as the final save in `onDestroy` or sign-out).
 * Disk write failures are logged and return false, leaving the last good file intact.
 */
class QueueStore(
    private val file: File,
    private val log: (String) -> Unit = {},
) {
    constructor(context: Context) : this(File(context.applicationContext.filesDir, "queue.json"))

    private val seqGen = AtomicLong(0)
    private var lastSeq = 0L

    /** Issues the next monotonically increasing sequence number for a queue snapshot or clear. */
    fun nextSeq(): Long = seqGen.incrementAndGet()

    @Synchronized
    fun load(): SavedQueue? = SafeFile.readOrNull(file)?.let { runCatching { SavedQueue.decode(it) }.getOrNull() }

    /**
     * Writes [queue] atomically when [seq] is newer than the last write or clear; skips older
     * snapshots arriving out of order. Returns true when the file was updated.
     */
    @Synchronized
    fun save(queue: SavedQueue, seq: Long = nextSeq()): Boolean {
        if (seq <= lastSeq) return false
        lastSeq = seq
        return try {
            SafeFile.write(file, queue.encode())
            true
        } catch (e: Exception) {
            log("queue: couldn't write the saved queue (${e.javaClass.simpleName})")
            false
        }
    }

    /**
     * Removes the saved queue when [seq] is newer than the last write or clear; skips older clears
     * arriving out of order. Returns true when the file was cleared.
     */
    @Synchronized
    fun clear(seq: Long = nextSeq()): Boolean {
        if (seq <= lastSeq) return false
        lastSeq = seq
        return try {
            SafeFile.delete(file)
            true
        } catch (e: Exception) {
            log("queue: couldn't delete the saved queue (${e.javaClass.simpleName})")
            false
        }
    }

    companion object {
        @Volatile
        private var shared: QueueStore? = null

        /** The process's shared store, keeping sequence ordering across service and sign-out. */
        fun of(context: Context): QueueStore = shared ?: synchronized(this) {
            shared ?: QueueStore(
                File(context.applicationContext.filesDir, "queue.json"),
                log = { AppLog.w("MarqueePlayback", it) },
            ).also { shared = it }
        }
    }
}
