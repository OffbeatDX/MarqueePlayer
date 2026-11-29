package com.offbeatdx.marquee.player.data

import android.content.Context
import com.offbeatdx.marquee.core.library.SafeFile
import com.offbeatdx.marquee.core.lyrics.LyricsOffsets
import com.offbeatdx.marquee.player.AppScope
import com.offbeatdx.marquee.player.diag.AppLog
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.io.File

/**
 * The lyrics timing the listener set per song (Now Playing's −/+ under synced lyrics, as the
 * desktop's `lyrics-offsets.json`), kept on the phone in `files/lyrics-offsets.json` by song id.
 * Read once at start; written off the main thread after each change. Sign out deletes it.
 */
object LyricsOffsetsStore {
    private const val TAG = "MarqueeLyrics"
    private lateinit var file: File
    private val writeLock = Mutex()
    private val _offsets = MutableStateFlow(LyricsOffsets.EMPTY)
    val offsets: StateFlow<LyricsOffsets> = _offsets.asStateFlow()

    fun init(context: Context) {
        file = File(context.applicationContext.filesDir, "lyrics-offsets.json")
        AppScope.launch(Dispatchers.IO) {
            val text = SafeFile.readOrNull(file)
            val read = LyricsOffsets.decode(text)
            // A change made before the file was read wins over it.
            if (_offsets.value.size == 0) _offsets.value = read
        }
    }

    fun set(songId: String, offsetMs: Long) {
        if (songId.isEmpty() || _offsets.value[songId] == offsetMs) return
        _offsets.value = _offsets.value.with(songId, offsetMs)
        save()
    }

    private fun save() {
        if (!::file.isInitialized) return
        AppScope.launch(Dispatchers.IO) {
            writeLock.withLock {
                try {
                    val now = _offsets.value
                    if (now.size == 0) SafeFile.delete(file) else SafeFile.write(file, now.encode())
                } catch (e: Exception) {
                    AppLog.w(TAG, "lyrics offsets: not saved", e)
                }
            }
        }
    }

    /** Sign out: the offsets go with the account's other data. */
    suspend fun clear() {
        writeLock.withLock {
            _offsets.value = LyricsOffsets.EMPTY
            if (::file.isInitialized) SafeFile.delete(file)
        }
    }
}
