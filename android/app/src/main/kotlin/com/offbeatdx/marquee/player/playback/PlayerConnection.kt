package com.offbeatdx.marquee.player.playback

import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.AppText
import com.offbeatdx.marquee.core.radio.Station
import com.offbeatdx.marquee.core.playback.StreamQuality
import com.offbeatdx.marquee.core.playback.PlayedFrom
import com.offbeatdx.marquee.core.playback.QualityLine
import android.content.ComponentName
import android.content.Context
import android.os.Bundle
import android.os.SystemClock
import androidx.compose.runtime.Immutable
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionError
import androidx.media3.session.SessionResult
import androidx.media3.session.SessionToken
import androidx.media3.session.SessionCommand
import com.google.common.util.concurrent.Futures
import com.offbeatdx.marquee.core.offline.Playable
import com.offbeatdx.marquee.player.art.Covers
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.player.net.NetworkMonitor
import com.offbeatdx.marquee.player.offline.Availability
import com.google.common.util.concurrent.ListenableFuture
import com.google.common.util.concurrent.MoreExecutors
import com.offbeatdx.marquee.core.subsonic.Song
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlin.coroutines.resume

/**
 * What the mini player and Now Playing draw. The position is a snapshot ([positionMs] at
 * [snapshotAtElapsedMs], moving at [speed] while [isPlaying]); the UI animates from it and never
 * asks the player for the position.
 */
@Immutable
data class NowPlaying(
    val hasItem: Boolean = false,
    val songId: String = "",
    val title: String = "",
    val artist: String = "",
    val artistId: String? = null,
    val album: String = "",
    val albumId: String? = null,
    val coverArt: String? = null,
    val isPlaying: Boolean = false,
    val buffering: Boolean = false,
    val positionMs: Long = 0,
    val snapshotAtElapsedMs: Long = 0,
    val speed: Float = 1f,
    val durationMs: Long = 0,
    val hasNext: Boolean = false,
    val hasPrevious: Boolean = false,
    val shuffle: Boolean = false,
    val repeatMode: Int = Player.REPEAT_MODE_OFF,
    val favourite: Boolean = false,
    val index: Int = 0,
    val sleep: SleepState = SleepState.Off,
    /**
     * A seek waits for the track to load (a live transcode, see the service): [positionMs] is where
     * it will go, held still until it does.
     */
    val seekPending: Boolean = false,
    /** What plays, for the quality line (technical details); null when nothing is known of the file. */
    val quality: QualityLine? = null,
    /** The radio station on air (then [title] and [artist] are what it says is playing), or null. */
    val station: Station? = null,
    /** The titles heard on the station this session, newest first. */
    val stationHeard: List<String> = emptyList(),
    /** A queue waits under the station ("Back to the queue"). */
    val queueAside: Boolean = false,
) {
    val live: Boolean get() = station != null

    /** Play or buffering-to-play: the button shows Pause. */
    val playingOrWill: Boolean get() = isPlaying || buffering

    fun positionAt(elapsedMs: Long): Long {
        val p = if (isPlaying && !seekPending) positionMs + ((elapsedMs - snapshotAtElapsedMs) * speed).toLong() else positionMs
        return if (durationMs > 0) p.coerceIn(0, durationMs) else p.coerceAtLeast(0)
    }
}

sealed interface SleepState {
    data object Off : SleepState
    data object EndOfTrack : SleepState
    data class At(val endsAtWallMs: Long) : SleepState
}

/**
 * One row of the queue sheet, in play order: [position] is its place in that order (what queue
 * moves take), [index] its timeline index (what playing and removing take), [uid] tells two
 * entries of the same song apart.
 */
@Immutable
data class QueueRow(
    val position: Int,
    val index: Int,
    val uid: Long,
    val song: Song,
    val title: String,
    val artist: String,
    val coverArt: String?,
    val durationMs: Long,
) {
    val songId: String get() = song.id
}

enum class FavouriteResult { Done, ReadOnly, Failed }

/**
 * The UI's MediaController to [PlaybackService], connected while the activity is started. All
 * playback goes through it. The queue is snapshotted only when the timeline changes.
 */
class PlayerConnection(private val context: Context) {
    private var future: ListenableFuture<MediaController>? = null
    private var controller: MediaController? = null
    private val _state = MutableStateFlow(NowPlaying())
    val state: StateFlow<NowPlaying> = _state.asStateFlow()
    private val _queue = MutableStateFlow<List<QueueRow>>(emptyList())
    val queue: StateFlow<List<QueueRow>> = _queue.asStateFlow()

    /** Called before a new queue starts (the activity asks for the notification permission once). */
    var onBeforePlay: (() -> Unit)? = null

    private val listener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            if (events.containsAny(Player.EVENT_TIMELINE_CHANGED, Player.EVENT_SHUFFLE_MODE_ENABLED_CHANGED)) snapshotQueue()
            snapshot()
        }
    }

    private val controllerListener = object : MediaController.Listener {
        override fun onExtrasChanged(controller: MediaController, extras: Bundle) = snapshot()

        override fun onCustomCommand(controller: MediaController, command: SessionCommand, args: Bundle): ListenableFuture<SessionResult> {
            if (command.customAction == PlaybackCommands.NOTICE) args.getString(PlaybackCommands.ARG_TEXT)?.let(Library::post)
            return Futures.immediateFuture(SessionResult(SessionResult.RESULT_SUCCESS))
        }
    }

    fun connect() {
        if (future != null) return
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val f = MediaController.Builder(context, token).setListener(controllerListener).buildAsync()
        future = f
        f.addListener({
            val c = runCatching { f.get() }.getOrNull() ?: return@addListener
            if (future !== f) {
                c.release()
                return@addListener
            }
            controller = c
            c.addListener(listener)
            snapshotQueue()
            snapshot()
        }, MoreExecutors.directExecutor())
    }

    fun disconnect() {
        controller?.removeListener(listener)
        future?.let { MediaController.releaseFuture(it) }
        future = null
        controller = null
    }

    /** Plays [songs] from [startIndex]; [shuffled] plays them in a random order (shuffle mode stays off). */
    fun playSongs(songs: List<Song>, startIndex: Int = 0, shuffled: Boolean = false) {
        val c = controller ?: return
        if (songs.isEmpty()) return
        var all = songs
        var start = startIndex
        if (!NetworkMonitor.online) {
            // Offline: what is downloaded or cached plays, the rest is left out.
            val tapped = songs.getOrNull(startIndex)
            if (!shuffled && startIndex > 0 && tapped != null && !Availability.canPlayOffline(tapped.id)) {
                Library.post(AppText.get(R.string.not_available_offline))
                return
            }
            val q = Playable.queueFrom(songs, startIndex) { Availability.canPlayOffline(it.id) }
            if (q == null) {
                Library.post(AppText.get(R.string.nothing_available_offline))
                return
            }
            all = q.first
            start = q.second
        }
        onBeforePlay?.invoke()
        val list = if (shuffled) all.shuffled() else all
        c.shuffleModeEnabled = false
        c.setMediaItems(list.map(SongItems::toMediaItem), if (shuffled) 0 else start.coerceIn(0, list.lastIndex), 0)
        c.prepare()
        c.play()
    }

    /** Plays an internet radio station live; the queue is set aside until "Back to the queue". */
    fun playStation(station: Station) {
        val c = controller ?: return
        onBeforePlay?.invoke()
        c.sendCustomCommand(PlaybackCommands.playStation, Bundle().apply { putString(PlaybackCommands.ARG_STATION, Station.encode(station)) })
    }

    /** The station ends and the queue set aside under it plays on. */
    fun backToQueue() {
        controller?.sendCustomCommand(PlaybackCommands.backToQueue, Bundle.EMPTY)
    }

    /**
     * "Play next" (right after the current song, in play order) or "Add to queue" (last). The
     * service inserts them so shuffle keeps them where they were put.
     */
    fun enqueue(all: List<Song>, next: Boolean) {
        val c = controller ?: return
        val songs = if (NetworkMonitor.online) all else all.filter { Availability.canPlayOffline(it.id) }
        if (songs.isEmpty()) {
            if (all.isNotEmpty()) Library.post(AppText.get(R.string.nothing_available_offline))
            return
        }
        if (c.mediaItemCount == 0) onBeforePlay?.invoke()
        val args = Bundle().apply {
            putString(PlaybackCommands.ARG_SONGS, SongItems.encodeSongs(songs))
            putBoolean(PlaybackCommands.ARG_NEXT, next)
        }
        c.sendCustomCommand(PlaybackCommands.enqueue, args)
    }

    /** Moves a queue entry from play position [from] to [to]. */
    fun moveInQueue(from: Int, to: Int) {
        val c = controller ?: return
        c.sendCustomCommand(PlaybackCommands.queueMove, Bundle().apply { putInt(PlaybackCommands.ARG_FROM, from); putInt(PlaybackCommands.ARG_TO, to) })
    }

    /**
     * Removes [row] from the queue (never the current one), and says so in the snackbar with Undo,
     * which puts it back where it was (the service keeps the entry a while).
     */
    fun removeFromQueue(row: QueueRow) {
        val c = controller ?: return
        if (row.index !in 0 until c.mediaItemCount) return
        // An entry made outside the app has no id of its own: it is removed without Undo.
        val uid = SongItems.uid(c.getMediaItemAt(row.index))
        c.sendCustomCommand(
            PlaybackCommands.queueRemove,
            Bundle().apply {
                putInt(PlaybackCommands.ARG_INDEX, row.index)
                putLong(PlaybackCommands.ARG_UID, uid)
            },
        )
        val text = if (row.title.isEmpty()) AppText.get(R.string.queue_removed) else AppText.get(R.string.queue_removed_named, row.title)
        if (uid != 0L && uid == row.uid) Library.post(text, AppText.get(R.string.undo)) { restoreToQueue(uid) } else Library.post(text)
    }

    /** Undo of [removeFromQueue]: entry [uid] back in its place. */
    private fun restoreToQueue(uid: Long) {
        controller?.sendCustomCommand(PlaybackCommands.queueRestore, Bundle().apply { putLong(PlaybackCommands.ARG_UID, uid) })
    }

    /** Removes everything after the current song in play order. */
    fun clearUpcoming() {
        val c = controller ?: return
        c.sendCustomCommand(PlaybackCommands.queueClearUpcoming, Bundle.EMPTY)
    }

    fun togglePlay() {
        val c = controller ?: return
        if (c.isPlaying || (c.playWhenReady && c.playbackState == Player.STATE_BUFFERING)) {
            c.pause()
        } else {
            if (c.playbackState == Player.STATE_IDLE) c.prepare()
            c.play()
        }
    }

    fun next() {
        if (_state.value.live) stepStation(1) else controller?.seekToNext()
    }

    fun previous() {
        if (_state.value.live) stepStation(-1) else controller?.seekToPrevious()
    }

    /** While a station plays, Previous and Next go through Your stations (the service picks which). */
    private fun stepStation(by: Int) {
        controller?.sendCustomCommand(PlaybackCommands.stationStep, Bundle().apply { putInt(PlaybackCommands.ARG_BY, by) })
    }
    fun seekTo(ms: Long) = controller?.seekTo(ms)

    /** Jumps to a queue entry (by its index in queue order) and plays. */
    fun playAt(index: Int) {
        val c = controller ?: return
        if (index !in 0 until c.mediaItemCount) return
        c.seekToDefaultPosition(index)
        if (c.playbackState == Player.STATE_IDLE) c.prepare()
        c.play()
    }

    fun toggleShuffle() {
        val c = controller ?: return
        c.shuffleModeEnabled = !c.shuffleModeEnabled
    }

    /** Off, all, one, off. */
    fun cycleRepeat() {
        val c = controller ?: return
        c.repeatMode = when (c.repeatMode) {
            Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
            Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
            else -> Player.REPEAT_MODE_OFF
        }
    }

    fun setSleepTimer(minutes: Int) {
        val c = controller ?: return
        c.sendCustomCommand(PlaybackCommands.sleepTimer, PlaybackCommands.sleepArgs(minutes))
    }

    /** Favourite or unfavourite the current song through the service (which updates the notification's heart). */
    suspend fun toggleFavourite(): FavouriteResult {
        val c = controller ?: return FavouriteResult.Failed
        val f = c.sendCustomCommand(PlaybackCommands.favourite, Bundle.EMPTY)
        val result = suspendCancellableCoroutine<SessionResult?> { cont ->
            f.addListener({ cont.resume(runCatching { f.get() }.getOrNull()) }, MoreExecutors.directExecutor())
        }
        return when (result?.resultCode) {
            SessionResult.RESULT_SUCCESS -> FavouriteResult.Done
            SessionError.ERROR_PERMISSION_DENIED -> FavouriteResult.ReadOnly
            else -> FavouriteResult.Failed
        }
    }

    /** The state's text again (the quality line), in the app's language: it changed. */
    fun languageChanged() = snapshot()

    private fun snapshot() {
        val c = controller ?: return
        val item = c.currentMediaItem
        val extras = c.sessionExtras
        val sleep = when (extras.getString(PlaybackCommands.EXTRA_SLEEP_MODE)) {
            "track" -> SleepState.EndOfTrack
            "at" -> SleepState.At(extras.getLong(PlaybackCommands.EXTRA_SLEEP_ENDS_AT_WALL))
            else -> SleepState.Off
        }
        val song = item?.let { songOf(it) }
        val station = Station.decode(extras.getString(PlaybackCommands.EXTRA_STATION))?.takeIf { it.mediaId == item?.mediaId }
        val icyTitle = extras.getString(PlaybackCommands.EXTRA_STATION_TITLE)
        val duration = if (station != null) 0 else c.duration.takeIf { it > 0 } ?: item?.mediaMetadata?.durationMs ?: 0
        val pendingSeek = if (extras.containsKey(PlaybackCommands.EXTRA_PENDING_SEEK_MS)) extras.getLong(PlaybackCommands.EXTRA_PENDING_SEEK_MS) else null
        _state.value = NowPlaying(
            hasItem = item != null,
            songId = item?.mediaId.orEmpty(),
            title = if (station != null) icyTitle ?: station.name else item?.mediaMetadata?.title?.toString().orEmpty(),
            artist = if (station != null) {
                extras.getString(PlaybackCommands.EXTRA_STATION_ARTIST) ?: if (icyTitle != null) station.name else AppText.get(R.string.core_now_live_radio)
            } else item?.mediaMetadata?.artist?.toString().orEmpty(),
            artistId = song?.artistId,
            album = item?.mediaMetadata?.albumTitle?.toString().orEmpty(),
            albumId = song?.albumId,
            coverArt = song?.coverArt,
            isPlaying = c.isPlaying,
            buffering = c.playWhenReady && c.playbackState == Player.STATE_BUFFERING,
            positionMs = pendingSeek ?: c.currentPosition,
            snapshotAtElapsedMs = SystemClock.elapsedRealtime(),
            speed = c.playbackParameters.speed,
            durationMs = duration,
            // A station steps through Your stations either way.
            hasNext = station != null || c.hasNextMediaItem(),
            hasPrevious = item != null,
            shuffle = c.shuffleModeEnabled,
            repeatMode = c.repeatMode,
            favourite = if (extras.containsKey(PlaybackCommands.EXTRA_FAVOURITE)) extras.getBoolean(PlaybackCommands.EXTRA_FAVOURITE) else song?.starred != null,
            index = c.currentMediaItemIndex,
            sleep = sleep,
            seekPending = pendingSeek != null,
            quality = song?.let { qualityOf(it, extras) },
            station = station,
            stationHeard = if (station != null) extras.getStringArrayList(PlaybackCommands.EXTRA_STATION_HEARD).orEmpty() else emptyList(),
            queueAside = station != null && extras.getBoolean(PlaybackCommands.EXTRA_QUEUE_ASIDE),
        )
    }

    /** The quality line: the service's decision for this song, once it has made one (else the original's). */
    private fun qualityOf(song: Song, extras: Bundle): QualityLine? {
        val mine = extras.getString(PlaybackCommands.EXTRA_QUALITY_SONG) == song.id
        val played = extras.getString(PlaybackCommands.EXTRA_QUALITY)?.takeIf { mine }?.let { StreamQuality.fromId(it, StreamQuality.ORIGINAL) }
        val from = extras.getString(PlaybackCommands.EXTRA_PLAYED_FROM)?.takeIf { mine }?.let { f -> PlayedFrom.entries.firstOrNull { it.name == f } }
        return QualityLine.of(song, played, from, AppText.words)
    }

    /** The current item's song, parsed once per item. */
    private var lastSong: Pair<String, Song?>? = null

    private fun songOf(item: MediaItem): Song? {
        lastSong?.let { (id, s) -> if (id == item.mediaId) return s }
        return SongItems.song(item).also { lastSong = item.mediaId to it }
    }

    /** The queue in play order (the shuffle order while shuffle is on). */
    private fun snapshotQueue() {
        val c = controller ?: return
        val tl = c.currentTimeline
        val shuffle = c.shuffleModeEnabled
        val order = ArrayList<Int>(tl.windowCount)
        if (!tl.isEmpty) {
            var i = tl.getFirstWindowIndex(shuffle)
            while (i != C.INDEX_UNSET && order.size < tl.windowCount) {
                order += i
                i = tl.getNextWindowIndex(i, Player.REPEAT_MODE_OFF, shuffle)
            }
        }
        _queue.value = order.mapIndexedNotNull { position, i ->
            if (i >= c.mediaItemCount) return@mapIndexedNotNull null
            val item = c.getMediaItemAt(i)
            val m = item.mediaMetadata
            QueueRow(
                position = position,
                index = i,
                uid = SongItems.uid(item).takeIf { it != 0L } ?: (i.toLong() shl 32),
                song = SongItems.song(item) ?: Song(item.mediaId),
                title = m.title?.toString().orEmpty(),
                artist = m.artist?.toString().orEmpty(),
                coverArt = SongItems.song(item)?.coverArt ?: Covers.coverIdOf(m.artworkUri),
                durationMs = m.durationMs ?: 0,
            )
        }
    }
}
