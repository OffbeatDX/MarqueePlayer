package com.offbeatdx.marquee.player.offline

import com.offbeatdx.marquee.player.R
import com.offbeatdx.marquee.player.i18n.AppText
import android.content.Context
import com.offbeatdx.marquee.player.diag.AppLog
import androidx.annotation.OptIn
import androidx.compose.runtime.Immutable
import androidx.media3.common.util.UnstableApi
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import com.offbeatdx.marquee.core.library.SafeFile
import com.offbeatdx.marquee.core.library.Throttle
import com.offbeatdx.marquee.core.offline.HeldDeletes
import com.offbeatdx.marquee.core.offline.ListDiff
import com.offbeatdx.marquee.core.offline.Pin
import com.offbeatdx.marquee.core.offline.PinChange
import com.offbeatdx.marquee.core.offline.PinKind
import com.offbeatdx.marquee.core.offline.PinSet
import com.offbeatdx.marquee.core.offline.Reconcile
import com.offbeatdx.marquee.core.playback.CacheKeys
import com.offbeatdx.marquee.core.playback.SourceFile
import com.offbeatdx.marquee.core.playback.StreamQuality
import com.offbeatdx.marquee.core.playback.forQueue
import com.offbeatdx.marquee.core.subsonic.Album
import com.offbeatdx.marquee.core.subsonic.Playlist
import com.offbeatdx.marquee.core.subsonic.Song
import com.offbeatdx.marquee.core.subsonic.SubsonicError
import com.offbeatdx.marquee.player.data.Item
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.player.net.NetState
import com.offbeatdx.marquee.player.net.NetworkMonitor
import com.offbeatdx.marquee.player.playback.MediaStores
import com.offbeatdx.marquee.player.session.errorMessage
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit

/** What is on the phone: songs complete in the downloads folder, bytes per song, the folder's size. */
@Immutable
data class Stored(
    val complete: Set<String> = emptySet(),
    val bytes: Map<String, Long> = emptyMap(),
    val totalBytes: Long = 0,
    /** Songs the server would not give (gone, say): not retried until they are pinned again. */
    val failed: Set<String> = emptySet(),
)

/** The download worker right now: running or not, and the song it is on. */
@Immutable
data class Activity(val running: Boolean = false, val songId: String? = null, val bytes: Long = 0, val length: Long = -1)

/** How far a pin is, for its button, the Downloads screen and the notification. */
@Immutable
data class PinProgress(
    val total: Int,
    val done: Int,
    val bytes: Long,
    val fraction: Float,
    val state: State,
    val failed: Int = 0,
) {
    enum class State { Done, Downloading, WaitingForWifi, WaitingForNetwork, Queued }

    val complete: Boolean get() = state == State.Done

    val label: String get() = when (state) {
        State.Done -> if (failed > 0) AppText.plural(R.plurals.download_done_failed, failed, failed) else AppText.get(R.string.downloaded)
        State.Downloading -> AppText.plural(R.plurals.download_downloading, total, done, total)
        State.WaitingForWifi -> AppText.get(R.string.download_waiting_wifi)
        State.WaitingForNetwork -> AppText.get(R.string.download_waiting_network)
        State.Queued -> AppText.get(R.string.download_queued)
    }
}

/**
 * Pinned albums, playlists and songs, kept for offline. The pins live in a small JSON file; the
 * songs in their own never-evicted SimpleCache ([MediaStores.downloads]), stored once however many
 * pins share them and deleted when the last pin goes ([PinSet]). A [DownloadWorker] (WorkManager,
 * on an unmetered network when "Wi-Fi only" is on) fetches what is missing and resumes where it
 * stopped; pinned playlists follow the server ([syncPlaylists]: on start, when the playlist page
 * opens, and daily on Wi-Fi while charging, [PlaylistSyncWorker]). Their covers are kept with them
 * ([CoverStore]), outside the evictable cover cache.
 */
@OptIn(UnstableApi::class)
object Downloads {
    private const val TAG = "MarqueeDownloads"
    const val WORK = "downloads"
    const val SYNC_WORK = "downloads-playlist-sync"
    private const val PLAYLISTS_SYNCED_AT = "playlists_synced_at"
    private const val COVERS_SYNCED_AT = "covers_synced_at"

    /** The qualities a download can be in (Settings > Downloads): the same five as streaming. */
    val QUALITIES: List<StreamQuality> = com.offbeatdx.marquee.core.settings.QualityChoices.OFFERED

    private lateinit var app: Context
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val mutex = Mutex()
    private var started = false

    private val _pins = MutableStateFlow(PinSet())
    val pins: StateFlow<PinSet> = _pins.asStateFlow()
    private val _stored = MutableStateFlow(Stored())
    val stored: StateFlow<Stored> = _stored.asStateFlow()
    private val _activity = MutableStateFlow(Activity())
    val activity: StateFlow<Activity> = _activity.asStateFlow()
    private val _quality = MutableStateFlow(StreamQuality.ORIGINAL)
    val quality: StateFlow<StreamQuality> = _quality.asStateFlow()
    private val _wifiOnly = MutableStateFlow(true)
    val wifiOnly: StateFlow<Boolean> = _wifiOnly.asStateFlow()

    /** Songs set aside (the server refused them) until pinned again; the worker, the UI and refresh touch it. */
    private val failed: MutableSet<String> = ConcurrentHashMap.newKeySet()

    private fun pinsFile() = File(app.filesDir, "downloads/pins.json")

    /**
     * False for the rest of the run when the pins file was there but damaged ([PinSet.load]): what
     * is stored is then never deleted for not being pinned (reconcile, the covers), only by the
     * user's own removals. False too until the file has been read.
     */
    @Volatile var pinsTrusted = false
        private set

    /** The pins file has been read ([init] reads it off the main thread). */
    private val ready = CompletableDeferred<Unit>()

    /** Returns once the pins are loaded; every change and every clean-up waits for it. */
    suspend fun awaitReady() = ready.await()
    private fun prefs() = app.getSharedPreferences("downloads", Context.MODE_PRIVATE)

    @Synchronized
    fun init(context: Context) {
        if (started) return
        started = true
        app = context.applicationContext
        _quality.value = StreamQuality.fromId(prefs().getString("quality", null), StreamQuality.ORIGINAL)
        _wifiOnly.value = prefs().getBoolean("wifi_only", true)
        CoverStore.init(app)
        // The pins file is read off the main thread (Application.onCreate runs for the widget, a
        // media button or a job too). Until then [pins] is empty and untrusted: nothing that changes
        // or deletes runs before [ready].
        scope.launch {
            val loaded = PinSet.load(pinsFile()) { AppLog.w(TAG, it) }
            _pins.value = loaded.pins
            pinsTrusted = loaded.trusted
            ready.complete(Unit)
            reconcile()
            if (_pins.value.wanted().any { it !in _stored.value.complete }) schedule()
            // Covers missing from the store (pinned before it existed, or fetched while offline): a
            // burst at most once a day, not at every cold start (the widget, a media button, a job);
            // the download worker's runs and a new pin fetch theirs anyway.
            val now = System.currentTimeMillis()
            val due = Throttle.isDue(prefs().getLong(COVERS_SYNCED_AT, 0), now, Throttle.COVER_SYNC_MS)
            if (due && NetworkMonitor.online) prefs().edit().putLong(COVERS_SYNCED_AT, now).apply()
            CoverStore.sync(_pins.value, fetch = due)
        }
    }

    // ---- Settings ----------------------------------------------------------------------------

    fun setQuality(q: StreamQuality) {
        _quality.value = q
        prefs().edit().putString("quality", q.id).apply()
    }

    /** Wi-Fi only changes the worker's constraint: the waiting work is replaced. */
    fun setWifiOnly(on: Boolean) {
        _wifiOnly.value = on
        prefs().edit().putBoolean("wifi_only", on).apply()
        if (missing().isNotEmpty()) schedule(replace = true)
    }

    // ---- Queries -------------------------------------------------------------------------------

    fun isDownloaded(songId: String): Boolean = songId in _stored.value.complete

    fun isPinned(kind: PinKind, id: String): Boolean = _pins.value.isPinned(kind, id)

    /** A pinned album as an album page can show it, with no network. */
    fun pinnedAlbum(id: String): Album? = _pins.value[Pin.keyOf(PinKind.Album, id)]?.let(::albumOf)

    fun pinnedPlaylist(id: String): Playlist? = _pins.value[Pin.keyOf(PinKind.Playlist, id)]?.let(::playlistOf)

    fun albumOf(p: Pin) = Album(
        id = p.id, name = p.name, artist = p.artist, artistId = p.artistId, coverArt = p.coverArt, year = p.year,
        songCount = p.songs.size, duration = p.songs.sumOf { it.duration ?: 0 }, song = p.songs,
    )

    fun playlistOf(p: Pin) = Playlist(
        id = p.id, name = p.name, coverArt = p.coverArt, changed = p.changed,
        songCount = p.songs.size, duration = p.songs.sumOf { it.duration ?: 0 }, entry = p.songs,
    )

    /** Songs wanted and not complete (and not given up on), in download order. */
    fun missing(): List<String> {
        val s = _stored.value
        return _pins.value.wanted().filter { it !in s.complete && it !in failed }
    }

    fun progressOf(pin: Pin, stored: Stored, activity: Activity, net: NetState, wifiOnly: Boolean): PinProgress {
        val ids = pin.songIds.distinct()
        val done = ids.count { it in stored.complete }
        val failedHere = ids.count { it in stored.failed && it !in stored.complete }
        val bytes = ids.sumOf { stored.bytes[it] ?: 0L }
        var fraction = if (ids.isEmpty()) 1f else done.toFloat() / ids.size
        val current = activity.songId
        if (activity.running && current != null && current in ids && current !in stored.complete && activity.length > 0) {
            fraction += (activity.bytes.toFloat() / activity.length).coerceIn(0f, 1f) / ids.size
        }
        val state = when {
            done + failedHere >= ids.size -> PinProgress.State.Done
            activity.running && current in ids -> PinProgress.State.Downloading
            !net.online -> PinProgress.State.WaitingForNetwork
            wifiOnly && !net.unmetered -> PinProgress.State.WaitingForWifi
            activity.running -> PinProgress.State.Queued
            else -> PinProgress.State.Downloading // about to start
        }
        return PinProgress(ids.size, done, bytes, fraction.coerceIn(0f, 1f), state, failedHere)
    }

    // ---- Pinning -------------------------------------------------------------------------------

    /** Pins an item: albums and playlists are read from the server (or the saved answer) first. */
    suspend fun pin(item: Item): Boolean {
        val now = System.currentTimeMillis()
        val pin = try {
            when (item) {
                is Item.OfAlbum -> {
                    val a = Library.album(item.album.id)
                    Pin(PinKind.Album, a.id, a.name, a.artist, a.artistId, a.coverArt, a.year, a.song.map { it.forQueue() }, now, now)
                }
                is Item.OfPlaylist -> {
                    val p = runCatching { Library.fetchPlaylist(item.playlist.id) }.getOrElse { Library.playlist(item.playlist.id) }
                    Pin(PinKind.Playlist, p.id, p.name, coverArt = p.coverArt, songs = p.entry.map { it.forQueue() }, pinnedAtMs = now, syncedAtMs = now, changed = p.changed)
                }
                is Item.OfSong -> {
                    val s = item.song
                    Pin(PinKind.Song, s.id, s.title, s.artist, s.artistId, s.coverArt, s.year, listOf(s.forQueue()), now, now)
                }
                is Item.OfArtist -> return false
            }
        } catch (e: SubsonicError) {
            Library.post(errorMessage(e))
            return false
        }
        if (pin.songs.isEmpty()) {
            Library.post(AppText.get(R.string.nothing_to_download))
            return false
        }
        val change = mutate { it.with(pin) }
        pin.songIds.forEach { failed.remove(it) }
        AppLog.i(TAG, "pinned ${pin.key}: ${pin.songs.size} songs, ${change.fetch.size} new to fetch")
        refresh()
        schedule()
        if (pin.kind == PinKind.Playlist) schedulePlaylistSync()
        // The covers come at once (a few hundred KB), so the item has its art offline even before
        // its songs are down; they wait for no Wi-Fi.
        scope.launch { CoverStore.sync(_pins.value, fetch = true); refresh() }
        Library.post(
            when {
                !NetworkMonitor.online -> AppText.get(R.string.download_when_online, pin.name)
                _wifiOnly.value && !NetworkMonitor.unmetered -> AppText.get(R.string.download_on_wifi, pin.name)
                else -> AppText.get(R.string.downloading_named, pin.name)
            },
        )
        return true
    }

    suspend fun unpin(key: String) {
        awaitReady()
        val name = _pins.value[key]?.name
        val change = mutate { it.without(key) }
        deleteSongs(change.release)
        CoverStore.sync(_pins.value, fetch = false)
        AppLog.i(TAG, "removed $key: ${change.release.size} songs deleted")
        afterRemoval()
        name?.let { Library.post(AppText.get(R.string.download_removed_named, it)) }
    }

    suspend fun removeAll() {
        val change = mutate { it.cleared() }
        deleteSongs(change.release)
        withContext(Dispatchers.IO) {
            // Anything left over (an interrupted write) goes too.
            val d = MediaStores.downloads(app)
            held.release(MediaStores.songIds(d)).forEach { MediaStores.removeSong(d, it) }
        }
        CoverStore.clear()
        AppLog.i(TAG, "removed every download: ${change.release.size} songs")
        afterRemoval()
    }

    private suspend fun afterRemoval() {
        refresh()
        if (missing().isEmpty()) WorkManager.getInstance(app).cancelUniqueWork(WORK)
        if (_pins.value.pins.none { it.kind == PinKind.Playlist }) WorkManager.getInstance(app).cancelUniqueWork(SYNC_WORK)
    }

    // ---- Playlists follow the server -------------------------------------------------------------

    /** A playlist as the server just gave it: if it is pinned and changed, the pin follows. */
    suspend fun onPlaylistFetched(p: Playlist) {
        awaitReady()
        val pin = _pins.value[Pin.keyOf(PinKind.Playlist, p.id)] ?: return
        val diff = ListDiff.of(pin.songIds, p.entry.map { it.id })
        // (A held shrink that the server took back is cleared by following the answer.)
        if (diff.isEmpty && pin.name == p.name && pin.shrinkSeen == null) return
        val change = mutate { it.followPlaylist(p.id, p.entry.map { s -> s.forQueue() }, p.changed, System.currentTimeMillis()) }
        if (change.held) {
            AppLog.w(TAG, "playlist ${p.id}: the server lists ${p.entry.size} of its ${pin.songs.size} songs; downloads kept until a later answer says the same")
            return
        }
        _pins.value[pin.key]?.let { renamed -> if (renamed.name != p.name) mutate { s -> s.with(renamed.copy(name = p.name, coverArt = p.coverArt)) } }
        deleteSongs(change.release)
        CoverStore.sync(_pins.value, fetch = true)
        AppLog.i(TAG, "playlist ${p.id} changed on the server: +${diff.added.size} -${diff.removed.size}; ${change.fetch.size} to fetch, ${change.release.size} deleted")
        refresh()
        if (change.fetch.isNotEmpty()) schedule()
    }

    /**
     * [syncPlaylists] when the app opens, at most once per [Throttle.PLAYLIST_SYNC_MS]: an activity
     * is created again for every rotation, and each sync costs one request per pinned playlist.
     */
    suspend fun syncPlaylistsIfDue(): Int {
        awaitReady()
        if (_pins.value.pins.none { it.kind == PinKind.Playlist }) return 0
        val now = System.currentTimeMillis()
        if (!Throttle.isDue(prefs().getLong(PLAYLISTS_SYNCED_AT, 0), now, Throttle.PLAYLIST_SYNC_MS)) return 0
        prefs().edit().putLong(PLAYLISTS_SYNCED_AT, now).apply()
        return syncPlaylists()
    }

    /** Every pinned playlist, fetched and followed (app start, the network back, the daily job). */
    suspend fun syncPlaylists(): Int {
        awaitReady()
        val lists = _pins.value.pins.filter { it.kind == PinKind.Playlist }
        var synced = 0
        for (pin in lists) {
            try {
                Library.fetchPlaylist(pin.id) // follows the pin (onPlaylistFetched)
                synced++
            } catch (e: SubsonicError) {
                AppLog.w(TAG, "playlist ${pin.id}: not synced (${e.javaClass.simpleName})")
                if (e is SubsonicError.Network) break
            }
        }
        if (lists.isNotEmpty()) AppLog.i(TAG, "playlists synced: $synced of ${lists.size}")
        return synced
    }

    // ---- The worker's side ---------------------------------------------------------------------

    fun setActivity(a: Activity) {
        _activity.value = a
    }

    fun markFailed(songId: String) {
        failed += songId
        _stored.value = _stored.value.copy(failed = HashSet(failed))
    }

    /**
     * The quality to fetch a song in: one already started is finished in its quality. Otherwise the
     * download quality, or the original for an Opus file that needs no transcode
     * ([StreamQuality.forSource]; the pin's copy of the song says what the file is).
     */
    fun downloadQualityFor(songId: String): StreamQuality {
        val d = MediaStores.downloads(app)
        return StreamQuality.CHOICES.firstOrNull { d.getCachedBytes(CacheKeys.song(songId, it), 0, Long.MAX_VALUE) > 0 }
            ?: _quality.value.forSource(pinnedSong(songId)?.let(SourceFile::of))
    }

    /** The song's length in seconds, from its pin, when known. */
    fun durationOf(songId: String): Int? = pinnedSong(songId)?.duration?.takeIf { it > 0 }

    private fun pinnedSong(songId: String): Song? =
        _pins.value.pins.firstNotNullOfOrNull { p -> p.songs.firstOrNull { it.id == songId } }

    fun isWanted(songId: String): Boolean = _pins.value.refCount(songId) > 0

    fun pinsWith(songId: String): List<Pin> = _pins.value.pins.filter { p -> p.songs.any { it.id == songId } }

    // ---- Plumbing ----------------------------------------------------------------------------

    private suspend fun mutate(block: (PinSet) -> PinChange): PinChange {
        // Never before the file is read: a change to the empty set would overwrite every pin.
        awaitReady()
        return mutex.withLock {
            val change = block(_pins.value)
            _pins.value = change.pins
            withContext(Dispatchers.IO) { SafeFile.write(pinsFile(), change.pins.encode()) }
            change
        }
    }

    /** Songs the player is reading are deleted once they leave the play window ([setPlaying]). */
    private val held = HeldDeletes()

    private suspend fun deleteSongs(ids: Set<String>) {
        if (ids.isEmpty()) return
        val now = held.release(ids)
        if (now.size < ids.size) AppLog.i(TAG, "${ids.size - now.size} songs playing now: deleted once they have played")
        withContext(Dispatchers.IO) {
            val d = MediaStores.downloads(app)
            now.forEach { MediaStores.removeSong(d, it) }
        }
    }

    /**
     * The songs the player is on (the current one and the next, which it may already have opened).
     * Their files are not deleted under it; a removal held back for them happens once they leave.
     */
    fun setPlaying(ids: Set<String>) {
        if (!started) return
        val free = held.setInUse(ids, ::isWanted)
        if (free.isEmpty()) return
        scope.launch {
            withContext(Dispatchers.IO) {
                val d = MediaStores.downloads(app)
                free.forEach { MediaStores.removeSong(d, it) }
            }
            AppLog.i(TAG, "${free.size} removed songs deleted now they have played")
            refresh()
        }
    }

    @Volatile private var healed = false

    /**
     * Leftovers (not wanted) are deleted; then [stored] is read from the folder. Once per process,
     * downloads that are a server's error answer stored by an older version go first
     * ([MediaStores.dropErrorReplies]): they are fetched again.
     */
    suspend fun reconcile() = withContext(Dispatchers.IO) {
        awaitReady()
        val d = MediaStores.downloads(app)
        if (!healed) {
            healed = true
            MediaStores.dropErrorReplies(d, "downloads")
        }
        val r = Reconcile.of(_pins.value.wanted(), MediaStores.songIds(d), emptySet())
        if (r.delete.isNotEmpty() && !pinsTrusted) {
            AppLog.w(TAG, "${r.delete.size} stored songs not pinned kept: the pins file was damaged")
        } else if (r.delete.isNotEmpty()) {
            held.release(r.delete.toSet()).forEach { MediaStores.removeSong(d, it) }
            AppLog.i(TAG, "deleted ${r.delete.size} songs nothing pins")
        }
        refresh()
    }

    /**
     * Reads what the downloads folder holds (in memory, cheap) into [stored]. A removed song the
     * player still holds ([held]) is left out: it is no longer a download, only a file waiting to go.
     */
    suspend fun refresh() = withContext(Dispatchers.IO) {
        val d = MediaStores.downloads(app)
        val going = held.heldIds.filterNotTo(HashSet(), ::isWanted)
        val all = MediaStores.songIds(d)
        val ids = all - going
        val complete = ids.filterTo(HashSet()) { MediaStores.completeQuality(d, it) != null }
        val bytes = ids.associateWith { MediaStores.bytesOf(d, it) }
        val goingBytes = all.filter { it in going }.sumOf { MediaStores.bytesOf(d, it) }
        _stored.value = Stored(complete, bytes, (d.cacheSpace - goingBytes).coerceAtLeast(0) + CoverStore.bytes(), HashSet(failed))
    }

    /** Starts (or queues behind the running one) the download work, with the network it needs. */
    fun schedule(replace: Boolean = false) {
        val network = if (_wifiOnly.value) NetworkType.UNMETERED else NetworkType.CONNECTED
        val request = OneTimeWorkRequestBuilder<DownloadWorker>()
            .setConstraints(Constraints.Builder().setRequiredNetworkType(network).setRequiresStorageNotLow(true).build())
            .setBackoffCriteria(androidx.work.BackoffPolicy.EXPONENTIAL, 30, TimeUnit.SECONDS)
            .build()
        val policy = if (replace) ExistingWorkPolicy.REPLACE else ExistingWorkPolicy.APPEND_OR_REPLACE
        WorkManager.getInstance(app).enqueueUniqueWork(WORK, policy, request)
        AppLog.i(TAG, "download work enqueued (${if (_wifiOnly.value) "unmetered" else "any"} network, ${missing().size} songs missing)")
    }

    /** The daily check of pinned playlists: on an unmetered network while charging. */
    private fun schedulePlaylistSync() {
        val request = PeriodicWorkRequestBuilder<PlaylistSyncWorker>(1, TimeUnit.DAYS)
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.UNMETERED).setRequiresCharging(true).build())
            .build()
        WorkManager.getInstance(app).enqueueUniquePeriodicWork(SYNC_WORK, ExistingPeriodicWorkPolicy.KEEP, request)
    }

    /** Sign out: every pin and download goes. */
    suspend fun clear() {
        WorkManager.getInstance(app).cancelUniqueWork(WORK)
        WorkManager.getInstance(app).cancelUniqueWork(SYNC_WORK)
        failed.clear()
        removeAll()
    }
}
