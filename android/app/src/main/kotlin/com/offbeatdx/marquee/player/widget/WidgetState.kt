package com.offbeatdx.marquee.player.widget

import android.content.Context
import androidx.media3.common.Player
import com.offbeatdx.marquee.core.radio.Station
import com.offbeatdx.marquee.player.art.Covers
import com.offbeatdx.marquee.player.data.Library
import com.offbeatdx.marquee.player.data.Stations
import com.offbeatdx.marquee.player.diag.AppLog
import com.offbeatdx.marquee.player.playback.PlaybackService
import com.offbeatdx.marquee.player.playback.SongItems
import com.offbeatdx.marquee.player.playback.StationStreams
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/**
 * What the Now playing widget shows: the current song (or station) and whether it plays, its heart.
 * Saved, so it survives the process: after playback stops it is the last queue's song, which Play
 * resumes. [hasItem] false means no queue at all (Shuffle all).
 */
@Serializable
data class WidgetState(
    val hasItem: Boolean = false,
    val songId: String = "",
    val title: String = "",
    val artist: String = "",
    val album: String = "",
    val coverId: String? = null,
    val playing: Boolean = false,
    /** The song's favourite, or for a station whether it is one of Your stations. */
    val favourite: Boolean = false,
    /** The station playing (JSON), or null for a song. */
    val station: String? = null,
) {
    fun stationOrNull(): Station? = station?.let(Station::decode)

    /** What the Radio widget shows of this: the station on air, or null. */
    val onAirId: String? get() = if (playing) stationOrNull()?.mediaId else null

    companion object {
        /** The state a player is in: playing means play is wanted (buffering included), so it doesn't flicker. */
        fun of(p: Player): WidgetState {
            val item = p.currentMediaItem ?: return WidgetState(playing = false)
            val m = item.mediaMetadata
            val playing = p.playWhenReady && p.playbackState != Player.STATE_ENDED
            StationStreams.stationOf(item)?.let { st ->
                // A station: its name (the widget isn't redrawn for each title it sends), live.
                return WidgetState(
                    hasItem = true, songId = item.mediaId, title = st.name, coverId = null, playing = playing,
                    favourite = Stations.kept(st) != null, station = Station.encode(st),
                )
            }
            val song = SongItems.song(item)
            return WidgetState(
                hasItem = true,
                songId = item.mediaId,
                title = m.title?.toString() ?: song?.title.orEmpty(),
                artist = m.artist?.toString() ?: song?.artist.orEmpty(),
                album = m.albumTitle?.toString() ?: song?.album.orEmpty(),
                coverId = song?.coverArt ?: Covers.coverIdOf(m.artworkUri),
                playing = playing,
                favourite = song?.let { Library.isFavourite(it.id, it.starred) } ?: false,
            )
        }
    }
}

/**
 * The Now playing widget's state, saved in SharedPreferences `widget` and held in memory: the service's
 * pusher and the widget's own buttons (a station's heart) both write it, so neither pushes what the
 * other already drew.
 */
object WidgetStore {
    private const val PREFS = "widget"
    private const val KEY = "state"
    private val json = Json { ignoreUnknownKeys = true }

    @Volatile
    private var held: WidgetState? = null

    fun current(context: Context): WidgetState = held ?: load(context).also { held = it }

    /**
     * The state as it is now: nothing plays without the playback service (the process was killed, by
     * an update or the system), so then the saved song or station shows stopped.
     */
    fun now(context: Context): WidgetState = current(context).let { if (PlaybackService.alive) it else it.copy(playing = false) }

    private fun load(context: Context): WidgetState =
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, null)
            ?.let { runCatching { json.decodeFromString(WidgetState.serializer(), it) }.getOrNull() } ?: WidgetState()

    fun save(context: Context, s: WidgetState) {
        held = s
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(KEY, json.encodeToString(WidgetState.serializer(), s)).apply()
    }
}

/** Changes made outside the playback service (a station's heart on the widget). */
object WidgetRefresh {
    suspend fun favourite(context: Context, value: Boolean) {
        val s = WidgetStore.current(context)
        if (s.favourite == value) return
        val n = s.copy(favourite = value)
        WidgetStore.save(context, n)
        if (!Widgets.anyPlaced(context, PlayerWidget::class.java)) return
        WidgetLive.data.value = WidgetLive.data.value?.copy(state = n) ?: WidgetLive.load(context, n, fetch = false)
        PlayerWidget.updateAll(context)
    }
}

/**
 * The playback service's side: a new state is pushed only when what a widget shows changes (the
 * track, play or pause, the heart, the station; the accent follows the cover), at most once per
 * 300 ms burst of player events. Now playing is redrawn for any of it, Radio only when the station
 * on air changes. Nothing runs on a timer, and nothing at all while no widget is placed.
 */
class WidgetPusher(private val context: Context, private val scope: CoroutineScope) {
    private var job: Job? = null
    /** The state waiting out the debounce, if any. */
    private var pending: WidgetState? = null
    private var pushes = 0

    /** A player event, a heart changed or Your stations changed: pushed if the widget's state differs. */
    fun onPlayer(p: Player) {
        val s = WidgetState.of(p)
        if (s == pending ?: WidgetStore.current(context)) return
        pending = s
        job?.cancel()
        job = scope.launch {
            delay(DEBOUNCE_MS)
            val before = WidgetStore.current(context)
            pending = null
            if (s == before) return@launch
            withContext(Dispatchers.IO) { WidgetStore.save(context, s) }
            if (before.onAirId != s.onAirId) RadioWidget.refresh(context, "station ${if (s.onAirId != null) "on air" else "off air"}")
            if (!Widgets.anyPlaced(context, PlayerWidget::class.java)) {
                // A widget placed later starts from the saved state.
                WidgetLive.data.value = null
                return@launch
            }
            // Cover and accent first, so a running Glance session recomposes once, complete.
            WidgetLive.data.value = WidgetLive.load(context, s, fetch = true)
            pushes++
            AppLog.i(TAG, "widget push #$pushes: ${describe(s)}")
            PlayerWidget.updateAll(context)
        }
    }

    /** The service is going away: whatever was playing has stopped, so the widgets show Play. */
    fun onServiceStopped() {
        job?.cancel()
        pending = null
        val before = WidgetStore.current(context)
        val s = before.copy(playing = false)
        if (s == before) return
        WidgetStore.save(context, s)
        WidgetLive.data.value = WidgetLive.data.value?.copy(state = s)
        // The service's scope ends with it; the update outlives it (the process usually does too).
        CoroutineScope(Dispatchers.Main + SupervisorJob()).launch {
            if (before.onAirId != null) RadioWidget.refresh(context, "service stopped")
            if (Widgets.anyPlaced(context, PlayerWidget::class.java)) {
                AppLog.i(TAG, "widget push: service stopped, paused")
                PlayerWidget.updateAll(context)
            }
        }
    }

    private fun describe(s: WidgetState) = when {
        !s.hasItem -> "empty"
        s.station != null -> if (s.playing) "station on air" else "station stopped"
        s.playing -> "playing ${s.songId}"
        else -> "paused ${s.songId}"
    } + if (s.favourite) ", favourite" else ""

    private companion object {
        const val TAG = "MarqueeWidget"
        const val DEBOUNCE_MS = 300L
    }
}
