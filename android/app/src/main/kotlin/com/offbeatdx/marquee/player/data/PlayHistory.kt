package com.offbeatdx.marquee.player.data

import android.content.Context
import com.offbeatdx.marquee.core.playback.forQueue
import com.offbeatdx.marquee.core.stats.Play
import com.offbeatdx.marquee.core.stats.PlayLog
import com.offbeatdx.marquee.core.subsonic.Song
import com.offbeatdx.marquee.player.diag.AppLog
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import java.io.File

/**
 * The plays counted on this phone, for the Listening page: `files/plays.jsonl`, a line per play
 * ([PlayLog]), appended on one background thread. Nothing of it leaves the phone; sign-out deletes it,
 * and Settings > Library can clear it. About 400 bytes a play.
 */
object PlayHistory {
    private const val TAG = "MarqueeHistory"
    private lateinit var file: File

    @OptIn(ExperimentalCoroutinesApi::class)
    private val io = Dispatchers.IO.limitedParallelism(1)

    private val _changed = MutableStateFlow(0)

    /** Bumped after every write, so an open Listening page computes again. */
    val changed: StateFlow<Int> = _changed.asStateFlow()

    fun init(context: Context) {
        file = File(context.applicationContext.filesDir, "plays.jsonl")
    }

    /** A play that counted (or the same play again with its final heard time). */
    suspend fun record(song: Song, startedAtWallMs: Long, heardMs: Long) {
        withContext(io) {
            runCatching { file.appendText(PlayLog.line(Play(startedAtWallMs, heardMs, song.forQueue().copy(genre = song.genre))) + "\n") }
                .onFailure { AppLog.w(TAG, "play not kept (${it.javaClass.simpleName})") }
        }
        _changed.value++
    }

    suspend fun load(): List<Play> = withContext(io) {
        if (!file.exists()) emptyList() else runCatching { file.useLines { PlayLog.parse(it) } }.getOrDefault(emptyList())
    }

    suspend fun sizeBytes(): Long = withContext(io) { if (file.exists()) file.length() else 0L }

    suspend fun clear() {
        withContext(io) { file.delete() }
        _changed.value++
    }
}
